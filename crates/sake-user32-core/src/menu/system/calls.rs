//! システムメニューを尋ねる関数と、項目を外す関数 (user32 の `GetSystemMenu`・`DeleteMenu`・`RemoveMenu`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::{Bool32, Flags, Hmenu, Hwnd, MenuItem};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::insert_system_menu;
use crate::cases::User32Case;
use crate::menu::{At, HIGH_FLAGS, MF_BYPOSITION, Menus};
use crate::stray::{Strays, missing};
use crate::styles::{
    WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL,
    is_captioned_popup,
};
use crate::windowmenu::WindowMenus;
use crate::restyle::WS_CHILD;
use crate::windows::Windows;

/// `GetSystemMenu` の借りる状態。
pub struct Asking<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// メニューの表。
    pub menus: &'a mut Menus,
}

/// 項目を外す関数の借りる状態。
pub struct Removing<'a> {
    /// メニューの表。
    pub menus: &'a mut Menus,
    /// ウィンドウのメニューの行。
    pub bars: &'a mut WindowMenus,
}

/// ウィンドウの様式が持つシステムメニュー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemMenu {
    /// 持たない。
    Absent,
    /// 7 つの項目のもの。
    Standard,
}

/// 見えるポップアップの、測った形。
const SHOWN_FORM: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS | WS_MINIMIZEBOX | WS_VISIBLE;

/// 様式 `style` のウィンドウのシステムメニュー。測っていない様式は `None`。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: 測った様式は WS_SYSMENU の有無で決まる @kani(user_measured_system_menu_style)
#[must_use]
pub const fn system_menu(style: u32) -> Option<SystemMenu> {
    const BOXES: u32 = WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
    let hidden = style & WS_CAPTION == WS_CAPTION && style & !(WS_CAPTION | BOXES | WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) == 0;
    // 最大化していても同じ棒を使う (guest/maxmenu.golden)。
    let shown_overlapped = style & !(WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_MAXIMIZE) == WS_VISIBLE | WS_CAPTION | BOXES;
    // 題名の欄と大きさの枠のある子 (guest/childcaption.golden)。棒は項目を変えない。
    let child = style & !(WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VSCROLL) == WS_CHILD | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME;
    if !hidden && !shown_overlapped && !child && style & !WS_CLIPCHILDREN != SHOWN_FORM && !is_captioned_popup(style & !WS_VISIBLE) {
        return None;
    }
    Some(if style & WS_SYSMENU == 0 { SystemMenu::Absent } else { SystemMenu::Standard })
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `GetSystemMenu`。
///
/// # Errors
///
/// NULL でない無いウィンドウ、測っていない様式、ハンドルが尽きたとき。
///
/// # 契約
/// - 後: NULL は ERROR_INVALID_WINDOW_HANDLE で 0。WS_SYSMENU の無い窓は 0。`revert` なら作ったメニューを壊して 0、他は窓ごとに一度だけ作るメニュー @test(a_window_takes_one_system_menu) @test(sake::guests sysmenuthick::the_default_host_matches_windows)
pub fn get_system_menu(view: Asking<'_>, (hwnd, revert): (Hwnd, Bool32)) -> Result<Answer, Halt> {
    if hwnd.0 == 0 {
        return missing(&view.strays, hwnd, 0);
    }
    let Some(window) = view.windows.get(&hwnd) else { return Err(refused(User32Case::UnmeasuredMissingWindow)) };
    match system_menu(window.style).ok_or(refused(User32Case::SystemMenuUnmeasuredStyle))? {
        SystemMenu::Absent => return Ok(Answer::new(0)),
        SystemMenu::Standard => {}
    }
    if revert.0 != FALSE {
        view.menus.destroy_system(hwnd);
        return Ok(Answer::new(0));
    }
    if let Some(made) = view.menus.system_of(hwnd) {
        return Ok(Answer::new(made.menu.get()));
    }
    let made = insert_system_menu(view.menus).ok_or(Halt::Exhausted(kome::Resource::HostMemory))?;
    view.menus.give_system(hwnd, made);
    Ok(Answer::new(made.menu.get()))
}

/// 下の段も壊すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Submenu {
    Destroyed,
    Kept,
}

/// 項目の指し方。上の 16 ビットの旗は拒む。
///
/// # 契約
/// - 拒む: 上の 16 ビットの旗があれば `None`
/// - 後: MF_BYPOSITION の有無 @kani(user_removed_menu_index)
const fn placed(flags: u32) -> Option<bool> {
    if flags & HIGH_FLAGS != 0 { None } else { Some(flags & MF_BYPOSITION != 0) }
}

fn take_out(view: Removing<'_>, (menu, item, flags): (Hmenu, MenuItem, Flags), submenu: Submenu) -> Result<Answer, Halt> {
    let Some(by_position) = placed(flags.0) else { return Ok(Answer::fail(WinError::INVALID_FLAGS, FALSE)) };
    if view.menus.get(menu.0).is_none() {
        return Ok(Answer::fail(WinError::INVALID_MENU_HANDLE, FALSE));
    }
    let Some((owner, index)) = view.menus.locate(menu.0, At { item: item.0, by_position }) else { return Ok(Answer::new(FALSE)) };
    let sub = view.menus.remove_item(owner, index).ok_or(refused(User32Case::DestroyedMenu))?.sub;
    if let (Some(sub), Submenu::Destroyed) = (sub, submenu) {
        view.menus.destroy(sub);
    }
    view.bars.forget_layout(owner);
    Ok(Answer::new(TRUE))
}

/// `DeleteMenu`。下の段も壊す。
///
/// # Errors
///
/// 壊したメニューの項目を外すとき。
///
/// # 契約
/// - 後: 上の 16 ビットの旗は ERROR_INVALID_FLAGS、無いメニューは ERROR_INVALID_MENU_HANDLE で FALSE。無い項目は最後のエラーを変えず FALSE @test(removing_keeps_the_submenu_and_deleting_destroys_it) @test(sake::guests menuodd::the_default_host_matches_windows)
pub fn delete_menu(view: Removing<'_>, args: (Hmenu, MenuItem, Flags)) -> Result<Answer, Halt> {
    take_out(view, args, Submenu::Destroyed)
}

/// `RemoveMenu`。下の段は残す。
///
/// # Errors
///
/// 壊したメニューの項目を外すとき。
///
/// # 契約
/// - 後: [`delete_menu`] と同じで、下の段は残る @test(removing_keeps_the_submenu_and_deleting_destroys_it) @test(sake::guests menuflag::the_default_host_matches_windows)
pub fn remove_menu(view: Removing<'_>, args: (Hmenu, MenuItem, Flags)) -> Result<Answer, Halt> {
    take_out(view, args, Submenu::Kept)
}
