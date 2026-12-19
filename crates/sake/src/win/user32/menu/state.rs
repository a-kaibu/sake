//! メニューの項目の印: SetMenuItemInfoA の MIIM_STATE と GetMenuState (NScripter がウィンドウの WM_CREATE とメニューの
//! 命令で項目の印をつけ外しするもの)。
//!
//! Windows 実機 (guest/menustate.golden) で測った規則:
//! - 番号で探す (MF_BYCOMMAND) ときは、位置の順に見て、サブメニューの項目はその中 (入れ子も) を先に探す
//!   ([`crate::win::user32::menu::Menus::find_command`])。
//! - GetMenuState は番号の項目なら印 (MF_CHECKED か 0)、位置で読むサブメニューの項目なら項目の数を 8 ビット左へずらして
//!   MF_POPUP を足したもの。無い番号と範囲の外の位置は -1 で、最後のエラーは変えない。メニューでないハンドルは -1 と
//!   ERROR_INVALID_MENU_HANDLE。
//! - SetMenuItemInfoA(MIIM_STATE) は番号でも位置でも (guest/menuicon.golden の最上段のポップアップ) fState の MFS_CHECKED を項目の印にして TRUE、最後のエラーは変えない。
//!   cbSize は 44 と 48 だけを受け、他は FALSE と ERROR_INVALID_PARAMETER (印は変えない)。無い番号は FALSE と
//!   ERROR_MENU_ITEM_NOT_FOUND、メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE。ウィンドウのメニューの
//!   印を変えても、ウィンドウの手続きへメッセージは来ない。変えた項目は計っていないことになる (最上段の項目なら、
//!   次にメニューの行を並べ直すとき WM_UAHMEASUREMENUITEM で計り直す。guest/setmenuerr.golden)。
//!
//! 測っていない使い方 (範囲の外の位置で変える SetMenuItemInfoA、MIIM_STATE の他の欄、MFS_CHECKED の他の状態、印のある
//! サブメニューの項目、255 を超える項目のサブメニュー、負の位置、16 ビットを超える番号、MF_BYCOMMAND と MF_BYPOSITION
//! の他の旗、読めない MENUITEMINFOA、大きさの誤りとメニューでないハンドルの組) は `Unsupported`。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::user32::menu::Target;
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// メニューの項目の印の関数。
pub static APIS: [Api; 2] = [
    api!(User32, "GetMenuState", get_menu_state, crate::win::api::FirstUse::CALLED),
    api!(User32, "SetMenuItemInfoA", set_menu_item_info_a, crate::win::api::FirstUse::CALLED),
];

/// 番号で項目を探す旗 (MF_BYCOMMAND)。
const MF_BYCOMMAND: u32 = 0x0000;
/// 位置で項目を探す旗 (MF_BYPOSITION)。
const MF_BYPOSITION: u32 = 0x0400;
/// 印のある項目 (MF_CHECKED、MFS_CHECKED)。
const MF_CHECKED: u32 = 0x0008;
/// サブメニューの項目 (MF_POPUP)。
const MF_POPUP: u32 = 0x0010;
/// GetMenuState がサブメニューの項目の数を置く位置。
const COUNT_SHIFT: u32 = 8;
/// GetMenuState が答えに置けるサブメニューの項目の数の最大。
const COUNT_LIMIT: usize = 0xFF;
/// 項目が無いときの答え。
const MISSING: u32 = u32::MAX;
/// MENUITEMINFOA の fMask の MIIM_STATE。
const MIIM_STATE: u32 = 0x0001;
/// 受ける MENUITEMINFOA の大きさ (WINVER 0x0400 の 44 と 0x0500 の 48)。
pub(in crate::win::user32) const INFO_SIZES: [u32; 2] = [44, 48];
/// MENUITEMINFOA の読む語 (cbSize・fMask・fType・fState)。
const INFO_HEAD: usize = 4;

/// # 契約
/// - 拒む: MF_BYCOMMAND と MF_BYPOSITION の他の旗、16 ビットを超える番号、負の位置、印のあるサブメニューの項目、255 を超える項目のサブメニュー、灰色の項目、番号で読むときに印のあるサブメニュー、kome の失敗なら `End`
/// - 後: 番号の項目は印 (MF_CHECKED か 0)、位置で読むサブメニューの項目は (項目の数 << 8) | MF_POPUP、無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menustate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_menu_state(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetMenuState";
    let menus = &ctx.dll().menus;
    if menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, MISSING);
    }
    let found = match flags {
        MF_BYCOMMAND => {
            let id = u16::try_from(item).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
            menus.find_command(menu, id).flatten()
        }
        MF_BYPOSITION => {
            if item.cast_signed() < 0 {
                return Err(unsupported(API, User32Case::NegativePosition));
            }
            usize::try_from(item).ok().filter(|&index| menus.get(menu).is_some_and(|found| index < found.items.len())).map(|index| (menu, index))
        }
        _ => return Err(unsupported(API, User32Case::OtherMenuFlags)),
    };
    let Some(entry) = found.and_then(|(owner, index)| menus.get(owner).and_then(|owner| owner.items.get(index))) else {
        return Ok(Reply::Return(MISSING));
    };
    if entry.grayed {
        return Err(unsupported(API, User32Case::GrayItem));
    }
    let mark = if entry.checked { MF_CHECKED } else { 0 };
    match entry.target {
        Target::Command(_) => Ok(Reply::Return(mark)),
        Target::Popup(_) if entry.checked => Err(unsupported(API, User32Case::SubmenuItemWithMark)),
        Target::Popup(sub) => {
            let count = menus.get(sub).map_or(0, |found| found.items.len());
            if count > COUNT_LIMIT {
                return Err(unsupported(API, User32Case::SubmenuOver255Items));
            }
            let count = u32::try_from(count).map_err(|_| unsupported(API, User32Case::SubmenuOver255Items))?;
            Ok(Reply::Return(count << COUNT_SHIFT | MF_POPUP))
        }
    }
}

/// # 契約
/// - 拒む: 範囲の外の位置、16 ビットを超える番号、読めない MENUITEMINFOA、MIIM_STATE の他の欄、MFS_CHECKED の他の状態、灰色の項目、大きさの誤りとメニューでないハンドルの組、kome の失敗なら `End`
/// - 後: 番号 (MF_BYCOMMAND) か位置の項目の印を fState の MFS_CHECKED にし、計っていないことにして TRUE (最後のエラーは変えない)。cbSize が 44 と 48 でなければ ERROR_INVALID_PARAMETER、無い番号は ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE (印は変えない) @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — MENUITEMINFOA を読むか、最後のエラーを書く途中で止まる。印は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_menu_item_info_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, by_position, info): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    const API: &str = "SetMenuItemInfoA";
    let Ok([size, mask, _, state]) = abi::read_value::<[u32; INFO_HEAD]>(ctx.core().process, ctx.env(), Va::new(info)).or_fault()? else {
        return Err(unsupported(API, User32Case::UnreadableMenuItemInfo));
    };
    if let Some(reply) = refuse_size(ctx, API, menu, size)? {
        return Ok(reply);
    }
    let known = ctx.dll().menus.get(menu).is_some();
    if mask != MIIM_STATE {
        return Err(unsupported(API, User32Case::OtherMenuStateMask));
    }
    if state & !MF_CHECKED != 0 {
        return Err(unsupported(API, User32Case::OtherMenuState));
    }
    if !known {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let found = match by_position {
        FALSE => {
            let id = u16::try_from(item).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
            ctx.dll().menus.find_command(menu, id).flatten()
        }
        _ => {
            let index = usize::try_from(item).map_err(|_| unsupported(API, User32Case::PositionOutOfRange))?;
            if ctx.dll().menus.get(menu).is_none_or(|entries| index >= entries.items.len()) {
                return Err(unsupported(API, User32Case::PositionOutOfRange));
            }
            Some((menu, index))
        }
    };
    let Some(entry) = found.and_then(|(owner, index)| ctx.dll_mut().menus.item_mut(owner, index)) else {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE);
    };
    if entry.grayed {
        return Err(unsupported(API, User32Case::GrayItem));
    }
    entry.checked = state == MF_CHECKED;
    entry.measured = false;
    Ok(Reply::Return(TRUE))
}

/// MENUITEMINFOA の cbSize を確かめる (SetMenuItemInfoA と InsertMenuItemA で同じ。guest/menustate.golden・insertmenu.golden)。
///
/// # 契約
/// - 拒む: 大きさの誤りとメニューでないハンドルの組、kome の失敗なら `End`
/// - 後: 44 と 48 なら `None`。他は ERROR_INVALID_PARAMETER と FALSE の答え @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, u32) -> Result<Option<Reply>, End>)]
pub(in crate::win::user32) fn refuse_size(ctx: &mut Ctx<'_, '_, User>, api: &'static str, menu: u32, size: u32) -> Result<Option<Reply>, End> {
    if INFO_SIZES.contains(&size) {
        return Ok(None);
    }
    if ctx.dll().menus.get(menu).is_none() {
        return Err(unsupported(api, User32Case::WrongSizeAndNotMenu));
    }
    ctx.fail(WinError::INVALID_PARAMETER, FALSE).map(Some)
}
