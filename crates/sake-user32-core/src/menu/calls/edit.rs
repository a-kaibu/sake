//! メニューを作り、壊し、印の絵を付ける関数。

use sake_winapi::args::{Flags, Hbitmap, Hmenu, MenuItem};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Menuing, not_menu, refused};
use crate::cases::User32Case;
use crate::menu::item::{Fields, Marks};
use crate::menu::{At, Menu};

/// 印の絵の幅 (下位) と高さ (上位)。96 dpi の Windows の SM_CXMENUCHECK と SM_CYMENUCHECK は、どちらも 15。
pub(in crate::menu) const MARK_SIZE: u32 = 15 << 16 | 15;

/// `CreateMenu()` と `CreatePopupMenu()`。
///
/// # Errors
///
/// ハンドルが尽きれば資源の上限。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば資源の上限
/// - 後: 項目の無い新しいメニューのハンドル (最後のエラーは変えない) @test(the_menu_functions_agree_with_the_table) @test(sake::guests menuedit::the_default_host_matches_windows)
pub fn create_menu(state: Menuing<'_>, (): ()) -> Result<Answer, Halt> {
    state.menus.insert(Menu::default()).map(|menu| Answer::new(menu.get())).ok_or(Halt::Exhausted(kome::Resource::HostMemory))
}

/// DestroyMenu が壊すメニューの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::menu) enum Ending {
    /// 行に項目を残して壊す (ウィンドウのメニュー。Windows 実機 guest/formbar.golden)。
    KeepsRow,
    /// 壊して忘れる。
    Gone,
}

/// 壊すメニューの立場。
#[derive(Clone, Copy, Debug)]
pub(in crate::menu) struct Held {
    /// ウィンドウのシステムメニューか。
    pub(in crate::menu) system: bool,
    /// 他のメニューのサブメニューか。
    pub(in crate::menu) submenu: bool,
    /// ウィンドウのメニューの行か。
    pub(in crate::menu) bar: bool,
}

/// DestroyMenu の壊し方。
///
/// # 契約
/// - 拒む: システムメニューと、他のメニューのサブメニュー (壊した後の項目の振る舞いを Windows で測っていない) @kani(user_destroyed_menu_ending)
/// - 後: ウィンドウのメニューなら [`Ending::KeepsRow`]、他は [`Ending::Gone`] @kani(user_destroyed_menu_ending) @test(sake::guests formbar::the_default_host_matches_windows)
pub(in crate::menu) const fn ending(held: Held) -> Result<Ending, User32Case> {
    match (held.system, held.submenu, held.bar) {
        (true, _, _) => Err(User32Case::DestroySystemMenu),
        (false, true, _) => Err(User32Case::DestroySubmenu),
        (false, false, true) => Ok(Ending::KeepsRow),
        (false, false, false) => Ok(Ending::Gone),
    }
}

/// `DestroyMenu(menu)`。
///
/// # Errors
///
/// システムメニューと他のメニューのサブメニューは扱わない。
///
/// # 契約
/// - 拒む: システムメニューと、他のメニューのサブメニュー
/// - 後: メニューとサブメニューを (入れ子まで) 壊して TRUE。ウィンドウのメニューでも壊し、行は [`crate::menu::Menus::destroy_attached`] のとおり残る (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(the_menu_functions_agree_with_the_table) @test(sake::guests vclform::the_default_host_matches_windows)
pub fn destroy_menu(state: Menuing<'_>, (menu,): (Hmenu,)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(FALSE);
    }
    let held = Held { system: state.menus.is_system(menu.0), submenu: state.menus.is_submenu(menu.0), bar: state.bars.holds(menu.0) };
    match ending(held).map_err(refused)? {
        Ending::KeepsRow => state.menus.destroy_attached(menu.0),
        Ending::Gone => state.menus.destroy(menu.0),
    }
    Ok(Answer::new(TRUE))
}

/// `SetMenuItemBitmaps(menu, item, flags, unchecked, checked)`。
///
/// # Errors
///
/// ウィンドウのメニューの行の項目は扱わない。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目
/// - 後: 番号か位置の項目 (区切りも) の印の絵を替えて TRUE (最後のエラーは変えない)。無い項目は ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(the_menu_functions_agree_with_the_table) @test(sake::guests menuradio::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
pub fn set_menu_item_bitmaps(state: Menuing<'_>, (menu, item, flags, unchecked, checked): (Hmenu, MenuItem, Flags, Hbitmap, Hbitmap)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_none() {
        return not_menu(FALSE);
    }
    let Some((owner, index)) = state.menus.locate(menu.0, At::flagged(item.0, flags)) else {
        return Ok(Answer::fail(WinError::MENU_ITEM_NOT_FOUND, FALSE));
    };
    if state.bars.holds(owner) {
        return Err(refused(User32Case::MarkMenuBarItem));
    }
    let marks = Fields { marks: Some(Marks { checked: checked.0, unchecked: unchecked.0 }), ..Fields::default() };
    state.menus.change_item(owner, index, marks).map_err(refused)?;
    Ok(Answer::new(TRUE))
}

/// `IsMenu(menu)`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 生きているメニューなら TRUE (最後のエラーは変えない)、他 (NULL も) は ERROR_INVALID_MENU_HANDLE で FALSE @test(the_menu_functions_agree_with_the_table) @test(sake::guests menuradio::the_default_host_matches_windows)
pub fn is_menu(state: Menuing<'_>, (menu,): (Hmenu,)) -> Result<Answer, Halt> {
    if state.menus.get(menu.0).is_some() { Ok(Answer::new(TRUE)) } else { not_menu(FALSE) }
}

/// `GetMenuCheckMarkDimensions()`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 下位に幅、上位に高さの 15 (最後のエラーは変えない) @kani(user_menu_mark_size) @test(sake::guests menuradio::the_default_host_matches_windows)
pub const fn get_menu_check_mark_dimensions(_: Menuing<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(MARK_SIZE))
}
