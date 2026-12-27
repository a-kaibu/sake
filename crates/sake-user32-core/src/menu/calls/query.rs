//! 項目を尋ね、状態と印を変える関数。

use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Bool32, Flags, Hmenu, MenuItem};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{MISSING, Menuing, not_menu, refused};
use crate::cases::User32Case;
use crate::menu::item::{MFS_CHECKED, MFS_DISABLED, MFS_GRAYED, Mask};
use crate::menu::radio::{Range, marked};
use crate::menu::whole::{Chosen, Gmdi, NO_ITEM};
use crate::menu::{At, HIGH_FLAGS, MF_BYPOSITION, NotMenu};

/// `GetMenuItemCount(menu)`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: メニューなら項目の数 (最後のエラーは変えない)。他は ERROR_INVALID_MENU_HANDLE で -1 @test(the_menu_functions_agree_with_the_table) @test(sake::guests menu::the_default_host_matches_windows)
pub fn get_menu_item_count(state: Menuing<'_>, (menu,): (Hmenu,)) -> Result<Answer, Halt> {
    let Some(found) = state.menus.get(menu.0) else { return not_menu(MISSING) };
    Ok(Answer::new(sake_num::Clamped::clamped(found.items.len())))
}

/// `GetSubMenu(menu, position)`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: その位置の項目がサブメニューならそのハンドル。サブメニューでない項目と範囲の外 (負も) は NULL (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で NULL @test(the_menu_functions_agree_with_the_table) @test(sake::guests menu::the_default_host_matches_windows)
pub fn get_sub_menu(state: Menuing<'_>, (menu, position): (Hmenu, MenuItem)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(0);
    }
    let sub = state.menus.item(menu.0, sake_num::host_len(position.0)).and_then(|item| item.sub);
    Ok(Answer::new(sub.absent(Absent::NotFound, 0)))
}

/// `GetMenuItemID(menu, position)`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: その位置の項目の番号。サブメニューの項目は -1 (最後のエラーは変えない)。範囲の外 (負も) は ERROR_INVALID_PARAMETER で -1。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(the_menu_functions_agree_with_the_table) @test(sake::guests menu::the_default_host_matches_windows)
pub fn get_menu_item_id(state: Menuing<'_>, (menu, position): (Hmenu, MenuItem)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(MISSING);
    }
    match state.menus.item(menu.0, sake_num::host_len(position.0)) {
        Some(item) => Ok(Answer::new(item.number())),
        None => Ok(Answer::fail(WinError::INVALID_PARAMETER, MISSING)),
    }
}

/// `GetMenuState(menu, item, flags)`。
///
/// # Errors
///
/// 255 を超える項目のサブメニューは扱わない。
///
/// # 契約
/// - 拒む: 255 を超える項目のサブメニュー
/// - 後: 上位の 16 ビットの旗があれば ERROR_INVALID_PARAMETER で -1。他は (MF_BYPOSITION の他の旗は見ない) 項目の [`crate::menu::Item::state_answer`]、無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(the_menu_functions_agree_with_the_table) @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
pub fn get_menu_state(state: Menuing<'_>, (menu, item, flags): (Hmenu, MenuItem, Flags)) -> Result<Answer, Halt> {
    let menus = state.menus;
    if menus.get(menu.0).is_none() {
        return not_menu(MISSING);
    }
    if flags.0 & HIGH_FLAGS != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, MISSING));
    }
    let Some(entry) = menus.locate(menu.0, At::flagged(item.0, flags)).and_then(|(owner, index)| menus.item(owner, index)) else {
        return Ok(Answer::new(MISSING));
    };
    let count = entry.sub.and_then(|sub| menus.get(sub)).map(|found| found.items.len()).absent(Absent::NotFound, 0);
    entry.state_answer(count).map(Answer::new).ok_or_else(|| refused(User32Case::SubmenuOver255Items))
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

/// 変える状態のビットと、ウィンドウのメニューの行の扱い。
#[derive(Clone, Copy)]
struct Change {
    mask: u32,
    bar: BarItem,
}

/// 項目を探し、状態のビット `change.mask` を旗のものに替えて前のビットを返す。
fn change_state(state: Menuing<'_>, (menu, item, flags): (Hmenu, MenuItem, Flags), change: Change) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(MISSING);
    }
    let Some((owner, index)) = state.menus.locate(menu.0, At::flagged(item.0, flags)) else {
        return Ok(Answer::new(MISSING));
    };
    if change.bar == BarItem::Fixed && state.bars.holds(owner) {
        return Err(refused(User32Case::MarkMenuBarItem));
    }
    let entry = state.menus.item_mut(owner, index).ok_or_else(|| refused(User32Case::DestroyedMenu))?;
    let (before, after) = (entry.state.bits() & change.mask, entry.state.replaced(Mask(change.mask), flags.0));
    if after != entry.state && flags.0 & HIGH_FLAGS != 0 {
        return Ok(Answer::fail(WinError::INVALID_FLAGS, MISSING));
    }
    entry.state = after;
    Ok(Answer::new(before))
}

/// `CheckMenuItem(menu, item, flags)`。
///
/// # Errors
///
/// ウィンドウのメニューの行の項目は扱わない。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目
/// - 後: 項目 (区切りとサブメニューの項目も) の印を MF_CHECKED のとおりにし (他の旗は見ない)、前の印 (MF_CHECKED か 0) を返す。状態が変わるときに上位の 16 ビットの旗があれば、変えずに ERROR_INVALID_FLAGS で -1。無い番号と範囲の外の位置は -1 (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(the_menu_functions_agree_with_the_table) @test(sake::guests menusep::the_default_host_matches_windows)
pub fn check_menu_item(state: Menuing<'_>, args: (Hmenu, MenuItem, Flags)) -> Result<Answer, Halt> {
    change_state(state, args, Change { mask: MFS_CHECKED, bar: BarItem::Fixed })
}

/// `EnableMenuItem(menu, item, flags)`。
///
/// # Errors
///
/// 無い (ウィンドウのメニューの行の項目も変える)。
///
/// # 契約
/// - 後: 項目の灰色 (MF_GRAYED) と選べない (MF_DISABLED) を旗のとおりにし (他の旗は見ない)、前の二つの和を返す。旗と項目の誤りの扱いは [`check_menu_item`] と同じ @test(the_menu_functions_agree_with_the_table) @test(sake::guests menusep::the_default_host_matches_windows)
pub fn enable_menu_item(state: Menuing<'_>, args: (Hmenu, MenuItem, Flags)) -> Result<Answer, Halt> {
    change_state(state, args, Change { mask: MFS_GRAYED | MFS_DISABLED, bar: BarItem::Free })
}

/// `CheckMenuRadioItem(menu, first, last, check, flags)`。
///
/// # Errors
///
/// ウィンドウのメニューの行の項目は扱わない。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目
/// - 後: 範囲の項目 ([`crate::menu::Menus::radio_items`]。MF_BYPOSITION の他の旗は見ない) を [`marked`] のとおりにし、選んだ項目に印を付けたら TRUE、範囲に選んだ項目が無ければ FALSE (最後のエラーは変えない)。範囲に項目が無ければ ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(the_menu_functions_agree_with_the_table) @test(sake::guests menuradio::the_default_host_matches_windows)
pub fn check_menu_radio_item(state: Menuing<'_>, (menu, first, last, check, flags): (Hmenu, MenuItem, MenuItem, MenuItem, Flags)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(FALSE);
    }
    let range = Range { first: first.0, last: last.0, by_position: flags.0 & MF_BYPOSITION != 0 };
    let items = state.menus.radio_items(menu.0, range);
    if items.is_empty() {
        return Ok(Answer::fail(WinError::MENU_ITEM_NOT_FOUND, FALSE));
    }
    if items.iter().any(|member| state.bars.holds(member.owner)) {
        return Err(refused(User32Case::MarkMenuBarItem));
    }
    let mut answer = FALSE;
    for member in items {
        let item = state.menus.item_mut(member.owner, member.index).ok_or_else(|| refused(User32Case::DestroyedMenu))?;
        (item.kind, item.state) = marked(item.kind, item.state, member.key == check.0);
        if member.key == check.0 {
            answer = TRUE;
        }
    }
    Ok(Answer::new(answer))
}

/// `SetMenuDefaultItem(menu, item, by_position)`。
///
/// # Errors
///
/// ウィンドウのメニューの行は扱わない。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行
/// - 後: [`crate::menu::Menus::set_default_item`] の答え。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(the_menu_functions_agree_with_the_table) @test(sake::guests menudefault::the_default_host_matches_windows)
pub fn set_menu_default_item(state: Menuing<'_>, (menu, item, by_position): (Hmenu, MenuItem, Bool32)) -> Result<Answer, Halt> {
    if state.bars.holds(menu.0) {
        return Err(refused(User32Case::MarkMenuBarItem));
    }
    match state.menus.set_default_item(menu.0, Chosen { item: item.0, by_position: by_position.0 != 0 }) {
        Ok(done) => Ok(Answer::new(u32::from(done))),
        Err(NotMenu) => not_menu(FALSE),
    }
}

/// `GetMenuDefaultItem(menu, by_position, flags)`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 既定の項目の位置 (`by_position` が 0 なら番号)。無ければ -1。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(the_menu_functions_agree_with_the_table) @test(sake::guests menudefault::the_default_host_matches_windows)
pub fn get_menu_default_item(state: Menuing<'_>, (menu, by_position, flags): (Hmenu, Bool32, Flags)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(NO_ITEM);
    }
    let answer = match state.menus.default_item(menu.0, Gmdi(flags.0)) {
        None => NO_ITEM,
        Some((index, _)) if by_position.0 != 0 => index,
        Some((_, item)) => item.id,
    };
    Ok(Answer::new(answer))
}
