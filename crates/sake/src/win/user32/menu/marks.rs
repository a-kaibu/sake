//! メニューの項目の印と、メニューかどうか: CheckMenuRadioItem・SetMenuItemBitmaps・IsMenu・GetMenuCheckMarkDimensions。
//!
//! Windows 実機 (guest/menuradio.golden) で測った規則:
//! - CheckMenuRadioItem は、範囲の項目 (区切りを除く) のうち選んだ一つに丸の印の種類 (MFT_RADIOCHECK) と印 (MFS_CHECKED) を付け、他は印だけを
//!   外す (種類は残る)。答えは選んだ項目に印を付けたか。範囲に項目が一つも無ければ FALSE と ERROR_MENU_ITEM_NOT_FOUND。
//!   番号の範囲は、在る番号のうち最も小さい項目を持つメニューの中だけ。区切りは無いものと同じ。
//! - どちらも MF_BYPOSITION の他の旗を見ない (guest/menuflag.golden)。SetMenuItemBitmaps は区切りにも付く。引数は印の無いときの絵、印のあるときの絵の順。
//! - IsMenu は NULL も含めてメニューでない値に FALSE と ERROR_INVALID_MENU_HANDLE。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, FirstUse, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::menu::item::{Fields, Kind, MFS_CHECKED, MFT_SEPARATOR, Marks, ItemState};
use crate::win::user32::menu::state::{MF_BYPOSITION, find};
use crate::win::user32::menu::{Menus, is_bar};

/// 印とメニューの判定の関数。
pub static APIS: [Api; 4] = [
    api!(User32, "CheckMenuRadioItem", check_menu_radio_item, FirstUse::CALLED),
    api!(User32, "GetMenuCheckMarkDimensions", get_menu_check_mark_dimensions, FirstUse::CALLED),
    api!(User32, "IsMenu", is_menu, FirstUse::CALLED),
    api!(User32, "SetMenuItemBitmaps", set_menu_item_bitmaps, FirstUse::CALLED),
];

/// 印の絵の幅 (下位) と高さ (上位)。96 dpi の Windows の SM_CXMENUCHECK と SM_CYMENUCHECK は、どちらも 15。
const MARK_SIZE: u32 = 15 << 16 | 15;

/// 範囲の項目 (区切りを除く) の、丸の印を付け直した後の種類と状態。`chosen` は選んだ項目か。
///
/// # 契約
/// - 後: 選んだ項目は種類に MFT_RADIOCHECK、状態に MFS_CHECKED が付く。他は状態の MFS_CHECKED だけが外れる @kani(menu_radio_marks) @test(sake::guests menuradio::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と状態はどの値でも (ビットを替えるだけ)
#[flux_rs::spec(fn(Kind, ItemState, bool) -> (Kind, ItemState))]
const fn radio_marked(kind: Kind, state: ItemState, chosen: bool) -> (Kind, ItemState) {
    if chosen { (kind.with_radio(), state.replaced(MFS_CHECKED, MFS_CHECKED)) } else { (kind, state.replaced(MFS_CHECKED, 0)) }
}

/// 丸の印を付けられる項目か。
///
/// # 契約
/// - 後: 在る、区切りでない項目なら真 @test(sake::guests menuflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Menus, u32, usize) -> bool)]
fn markable(menus: &Menus, menu: u32, index: usize) -> bool {
    menus.item(menu, index).is_some_and(|item| !item.kind.has(MFT_SEPARATOR))
}

/// メニュー `menu` の、番号 `first` から `last` までの項目。
///
/// # 契約
/// - 後: 範囲のうち在る番号を小さい順に [`Menus::find_command`] で探した区切りでない項目のうち、最も小さい番号の項目と同じメニューのもの (番号、持つメニュー、位置) @test(sake::guests menuradio::the_default_host_matches_windows) @test(radio_ranges_stay_in_the_menu_of_the_lowest_id)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Menus, u32, u32, u32) -> Vec<(u32, u32, usize)>)]
fn by_command(menus: &Menus, menu: u32, first: u32, last: u32) -> Vec<(u32, u32, usize)> {
    let mut found: Vec<(u32, u32, usize)> = Vec::new();
    for id in menus.ids(menu).into_iter().filter(|id| (first..=last).contains(id)) {
        if let Some((owner, index)) = find(menus, menu, id, false).filter(|&(owner, index)| markable(menus, owner, index))
            && found.first().is_none_or(|&(_, holder, _)| holder == owner)
        {
            found.push((id, owner, index));
        }
    }
    found
}

/// メニュー `menu` の、位置 `first` から `last` までの項目。
///
/// # 契約
/// - 後: 範囲のうち在る位置の区切りでない項目 (位置、`menu`、位置) @test(sake::guests menuradio::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (在る項目だけを数える)
#[flux_rs::spec(fn(&Menus, u32, u32, u32) -> Vec<(u32, u32, usize)>)]
fn by_position(menus: &Menus, menu: u32, first: u32, last: u32) -> Vec<(u32, u32, usize)> {
    let count = menus.get(menu).map_or(0, |menu| menu.items.len());
    let mut found = Vec::new();
    for (position, index) in (0u32..).zip(0..count) {
        if (first..=last).contains(&position) && markable(menus, menu, index) {
            found.push((position, menu, index));
        }
    }
    found
}

/// メニュー `menu` の、番号か位置 (`by_position`) が範囲 `first` から `last` までの項目。
///
/// # 契約
/// - 後: 位置なら [`by_position`]、番号なら [`by_command`] の項目 (番号か位置、持つメニュー、位置) @test(radio_ranges_stay_in_the_menu_of_the_lowest_id)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Menus, u32, (u32, u32), bool) -> Vec<(u32, u32, usize)>)]
pub(super) fn radio_items(menus: &Menus, menu: u32, (first, last): (u32, u32), positions: bool) -> Vec<(u32, u32, usize)> {
    if positions { by_position(menus, menu, first, last) } else { by_command(menus, menu, first, last) }
}

/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目、kome の失敗なら `End`
/// - 後: 範囲の項目 ([`radio_items`]。MF_BYPOSITION の他の旗は見ない) を [`radio_marked`] のとおりにし、選んだ項目に印を付けたら TRUE、範囲に選んだ項目が無ければ FALSE (最後のエラーは変えない)。範囲に項目が無ければ ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuradio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn check_menu_radio_item(ctx: &mut Ctx<'_, '_, User>, (menu, first, last, check, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CheckMenuRadioItem";
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let items = radio_items(&ctx.dll().menus, menu, (first, last), flags & MF_BYPOSITION != 0);
    if items.is_empty() {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE);
    }
    if items.iter().any(|&(_, owner, _)| is_bar(ctx, owner)) {
        return Err(unsupported(API, User32Case::MarkMenuBarItem));
    }
    let mut marked = FALSE;
    for (id, owner, index) in items {
        let item = ctx.dll_mut().menus.item_mut(owner, index).ok_or(unsupported(API, User32Case::DestroyedMenu))?;
        (item.kind, item.state) = radio_marked(item.kind, item.state, id == check);
        if id == check {
            marked = TRUE;
        }
    }
    Ok(Reply::Return(marked))
}

/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目、kome の失敗なら `End`
/// - 後: 番号か位置の項目 (区切りも) の印の絵を、印の無いとき `unchecked`・印のあるとき `checked` にして TRUE (最後のエラーは変えない)。無い項目は ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuradio::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。項目は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_menu_item_bitmaps(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags, unchecked, checked): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetMenuItemBitmaps";
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let Some((owner, index)) = find(&ctx.dll().menus, menu, item, flags & MF_BYPOSITION != 0) else {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE);
    };
    if is_bar(ctx, owner) {
        return Err(unsupported(API, User32Case::MarkMenuBarItem));
    }
    let marks = Fields { marks: Some(Marks { checked, unchecked }), ..Fields::default() };
    ctx.dll_mut().menus.change_item(owner, index, marks).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 生きているメニューなら TRUE (最後のエラーは変えない)、他 (NULL も) は ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuradio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_menu(ctx: &mut Ctx<'_, '_, User>, (menu,): (u32,)) -> Result<Reply, End> {
    if ctx.dll().menus.get(menu).is_some() { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE) }
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位に幅、上位に高さの 15 (最後のエラーは変えない) @kani(user_menu_mark_size) @test(sake::guests menuradio::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
const fn get_menu_check_mark_dimensions(_ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(MARK_SIZE))
}

#[cfg(kani)]
mod proofs;
