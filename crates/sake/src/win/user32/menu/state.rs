//! メニューの項目を探す・状態を読む・状態だけを替える関数: GetMenuState・CheckMenuItem・EnableMenuItem (NScripter がウィンドウの WM_CREATE と
//! メニューの命令で項目の印をつけ外しするもの)。
//!
//! Windows 実機 (guest/menustate.golden・menufields.golden) で測った規則:
//! - 番号で探す (MF_BYCOMMAND) ときは、位置の順に見て、サブメニューの項目はその中 (入れ子も) を先に探す
//!   ([`crate::win::user32::menu::Menus::find_command`])。番号は 32 ビットの全体を比べる。
//! - GetMenuState は [`Item::state_answer`]。無い番号と範囲の外の位置は -1 で、最後のエラーは変えない。メニューでないハンドルは -1 と
//!   ERROR_INVALID_MENU_HANDLE。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, unsupported};
use crate::win::user32::frame::FirstUse;
use crate::win::args::{Flags, Hmenu, MenuItem};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::menu::item::{MFS_CHECKED, MFS_DISABLED, MFS_GRAYED};
use crate::win::user32::menu::{Menus, is_bar};

/// メニューの項目の状態の関数。
pub static APIS: [Api; 3] = [
    row!(User32, "GetMenuState", get_menu_state, FirstUse::CALLED),
    row!(User32, "CheckMenuItem", check_menu_item),
    row!(User32, "EnableMenuItem", enable_menu_item),
];

/// 位置で項目を探す旗 (MF_BYPOSITION)。
pub(super) const MF_BYPOSITION: u32 = 0x0400;
/// メニューの関数が断る旗のビット (上位の 16 ビット。Windows 実機 guest/menuflag.golden)。
pub(super) const HIGH_FLAGS: u32 = 0xFFFF_0000;
/// 項目が無いときの答え。
const MISSING: u32 = u32::MAX;

/// メニュー `menu` から項目 `item` を、位置 (`by_position`) か番号で探す。
///
/// # 契約
/// - 拒む: 無い番号・範囲の外 (負も) の位置・メニューでないハンドルは `None`
/// - 後: 番号なら [`Menus::find_command`] の項目、位置ならその位置の項目 (持つメニューのハンドルと位置) @test(sake::guests menusep::the_default_host_matches_windows) @test(sake::guests menuquery::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って探すだけ)
pub(super) fn find(menus: &Menus, menu: u32, item: u32, by_position: bool) -> Option<(u32, usize)> {
    if !by_position {
        return menus.find_command(menu, item).ok().flatten();
    }
    let index = crate::guest::host_len(item);
    menus.item(menu, index).map(|_| (menu, index))
}

/// # 契約
/// - 拒む: 255 を超える項目のサブメニュー、kome の失敗なら `End`
/// - 後: 上位の 16 ビットの旗があれば ERROR_INVALID_PARAMETER で -1。他は (MF_BYPOSITION の他の旗は見ない) 項目の [`crate::win::user32::menu::Item::state_answer`]、無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags)) -> Result<Reply, End>)]
fn get_menu_state(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags): (Hmenu, MenuItem, Flags)) -> Result<Reply, End> {
    const API: &str = "GetMenuState";
    let menus = &ctx.dll().menus;
    if menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, MISSING);
    }
    if flags.0 & HIGH_FLAGS != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, MISSING);
    }
    let Some(entry) = find(menus, menu.0, item.0, flags.0 & MF_BYPOSITION != 0).and_then(|(owner, index)| menus.item(owner, index)) else {
        return Ok(Reply::Return(MISSING));
    };
    let count = entry.sub.and_then(|sub| menus.get(sub)).map_or(0, |found| found.items.len());
    entry.state_answer(count).map(Reply::Return).ok_or(unsupported(API, User32Case::SubmenuOver255Items))
}

/// ウィンドウのメニューの行の項目を変えてよいか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarItem {
    /// 変えてはいけない (測っていない)。
    Fixed,
    /// 変えてよい (見えるウィンドウのものでも何も送らず、次に描き直すまで描かない。Windows 実機 guest/formmenu.golden の enable.bar・
    /// formshow.golden の enable.gray)。
    Free,
}

/// CheckMenuItem・EnableMenuItem: 項目を探し、状態のビット `mask` を旗のものに替えて前のビットを返す。
///
/// # 契約
/// - 拒む: `bar` の許さないウィンドウのメニューの行の項目、kome の失敗なら `End`
/// - 後: 見つけた項目の状態の `mask` のビットは旗のもの (他は前のまま)、答えは前の `mask` のビット。状態が変わるときに上位の 16 ビットの旗があれば、変えずに ERROR_INVALID_FLAGS で -1 (変わらなければ旗を見ない)。無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hmenu, MenuItem, Flags), BarItem, u32) -> Result<Reply, End>)]
fn change_state(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (menu, item, flags): (Hmenu, MenuItem, Flags), bar: BarItem, mask: u32) -> Result<Reply, End> {
    if ctx.dll().menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, MISSING);
    }
    let Some((owner, index)) = find(&ctx.dll().menus, menu.0, item.0, flags.0 & MF_BYPOSITION != 0) else {
        return Ok(Reply::Return(MISSING));
    };
    let fixed = match bar {
        BarItem::Fixed => is_bar(ctx, owner),
        BarItem::Free => false,
    };
    if fixed {
        return Err(unsupported(api, User32Case::MarkMenuBarItem));
    }
    let entry = ctx.dll_mut().menus.item_mut(owner, index).ok_or(unsupported(api, User32Case::DestroyedMenu))?;
    let (before, after) = (entry.state.bits() & mask, entry.state.replaced(mask, flags.0));
    if after != entry.state && flags.0 & HIGH_FLAGS != 0 {
        return ctx.fail(WinError::INVALID_FLAGS, MISSING);
    }
    entry.state = after;
    Ok(Reply::Return(before))
}

/// # 契約
/// - 拒む: [`change_state`] の拒むもの
/// - 後: 項目 (区切りとサブメニューの項目も) の印を MF_CHECKED のとおりにし (他の旗は見ない)、前の印 (MF_CHECKED か 0) を返す。無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags)) -> Result<Reply, End>)]
fn check_menu_item(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Flags)) -> Result<Reply, End> {
    change_state(ctx, "CheckMenuItem", args, BarItem::Fixed, MFS_CHECKED)
}

/// # 契約
/// - 拒む: [`change_state`] の拒むもの
/// - 後: 項目 (区切りとサブメニューの項目も) の灰色 (MF_GRAYED) と選べない (MF_DISABLED) を旗のとおりにし (他の旗は見ない)、前の二つの和を返す。無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags)) -> Result<Reply, End>)]
fn enable_menu_item(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Flags)) -> Result<Reply, End> {
    change_state(ctx, "EnableMenuItem", args, BarItem::Free, MFS_GRAYED | MFS_DISABLED)
}
