//! ウィンドウの有る無しと状態を尋ねる関数 (user32 の `IsWindow`・`IsWindowVisible`・`IsZoomed`・`IsIconic`・`GetParent`・`GetDlgCtrlID`)。
//!
//! 既定の IME のウィンドウはウィンドウの表に無いが、呼んだスレッドのものは Windows で測った答えを持つ。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::ancestry::{id_word, listed, parent_answer};
use crate::window::SHELL;
use crate::cases::User32Case;
use crate::dpi::metrics::SCREEN_DPI;
use crate::stray::{Strays, missing};
use crate::styles::{WS_MAXIMIZE, WS_MINIMIZE};
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

/// 既定の IME のウィンドウと文字の入力のためのウィンドウの番号を知る状態。
pub trait ImeThreads {
    /// その番号のウィンドウの持ち主のスレッド (どちらでもなければ `None`)。
    fn ime_thread(&self, hwnd: Hwnd) -> Option<ThreadId>;
    /// `thread` の既定の IME のウィンドウ。
    fn default_ime(&self, thread: ThreadId) -> Option<Hwnd>;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// IME のウィンドウ。
    pub ime: &'a dyn ImeThreads,
    /// 呼んだスレッドの最初の一番上のウィンドウ (既定の IME のウィンドウの親)。
    pub ime_parent: Option<Hwnd>,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ウィンドウのメニューの行。
    pub menus: &'a WindowMenus,
}

/// `hwnd` が呼んだスレッドの既定の IME のウィンドウか。
fn own_ime(view: &View<'_>, hwnd: Hwnd) -> Result<bool, Halt> {
    let Some(owner) = view.ime.ime_thread(hwnd) else { return Ok(false) };
    if owner != view.thread || view.ime.default_ime(owner) != Some(hwnd) {
        return Err(Halt::Refused(Case::from(User32Case::ImeWindowOtherUse)));
    }
    Ok(true)
}

/// `IsWindow`。
///
/// # Errors
///
/// 他のスレッドの既定の IME のウィンドウ、引き継いだコンボボックスの開く一覧と、文字の入力のためのウィンドウ。
///
/// # 契約
/// - 後: ウィンドウかデスクトップか呼んだスレッドの既定の IME のウィンドウなら 1、無ければ 0 @test(only_windows_and_the_desktop_exist) @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests immwnd::the_default_host_matches_windows)
pub fn is_window(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if view.strays.combo.combo_list(hwnd) {
        return Err(Halt::Refused(Case::from(User32Case::ComboListWindow)));
    }
    let exists = hwnd == view.desktop || hwnd.0 == SHELL || view.windows.contains_key(&hwnd) || own_ime(&view, hwnd)?;
    Ok(Answer::new(u32::from(exists)))
}

/// `GetDpiForWindow`。画面の倍率は 100% なので、在るウィンドウはどれも画面の DPI。
///
/// # Errors
///
/// [`is_window`] の拒むハンドル。
///
/// # 契約
/// - 後: 在るウィンドウ (デスクトップを含む) は 96 で最後のエラーは変えない。他は 0 と ERROR_INVALID_PARAMETER @test(only_windows_have_a_dpi) @test(sake::guests dpisys::the_default_host_matches_windows) @test(sake::guests x64dpi::the_default_host_matches_windows)
pub fn get_dpi_for_window(view: View<'_>, args: (Hwnd,)) -> Result<Answer, Halt> {
    Ok(match is_window(view, args)?.value {
        FALSE => Answer::fail(WinError::INVALID_PARAMETER, 0),
        _ => Answer::new(SCREEN_DPI),
    })
}

/// `IsWindowVisible`。
///
/// # Errors
///
/// 無いウィンドウ。
///
/// # 契約
/// - 後: 自分と親から上の全てが見えれば TRUE、他 (IME のウィンドウも) は FALSE @test(visibility_follows_the_style) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests japan::wizlong::the_japanese_host_matches_windows)
pub fn is_window_visible(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if view.ime.ime_thread(hwnd).is_some() {
        return Ok(Answer::new(FALSE));
    }
    if hwnd.0 == SHELL {
        return Ok(Answer::new(TRUE));
    }
    if !view.windows.contains_key(&hwnd) {
        return Err(Halt::Refused(Case::from(User32Case::MissingWindow)));
    }
    Ok(Answer::new(u32::from(view.windows.shown(hwnd))))
}

/// `IsZoomed`: 様式に WS_MAXIMIZE があれば TRUE。
///
/// # Errors
///
/// 無いウィンドウ。
///
/// # 契約
/// - 後: WS_MAXIMIZE があれば TRUE @test(the_state_follows_the_style) @test(sake::guests dialog::the_default_host_matches_windows)
pub fn is_zoomed(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return Err(Halt::Refused(Case::from(User32Case::MissingWindow))) };
    Ok(Answer::new(u32::from(window.style & WS_MAXIMIZE != 0)))
}

/// IsIconic の答え。
///
/// # 契約
/// - 後: 様式に WS_MINIMIZE が立てば TRUE、無ければ FALSE (Windows 実機 guest/ownedpop.golden の iconic.popup・iconic.owner) @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_iconic_style)
const fn iconic_answer(style: u32) -> u32 {
    if style & WS_MINIMIZE == 0 { FALSE } else { TRUE }
}

/// `IsIconic`。
///
/// # 契約
/// - 後: [`iconic_answer`] (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(the_state_follows_the_style) @test(sake::guests ownedpop::the_default_host_matches_windows)
pub fn is_iconic(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
    Ok(Answer::new(iconic_answer(window.style)))
}

/// `GetParent`。
///
/// # Errors
///
/// 他のスレッドの既定の IME のウィンドウと、文字の入力のためのウィンドウ。
///
/// # 契約
/// - 後: 呼んだスレッドの既定の IME のウィンドウはその持ち主、他は [`parent_answer`] (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(a_child_has_its_parent) @test(sake::guests dialog::the_default_host_matches_windows)
pub fn get_parent(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if own_ime(&view, hwnd)?
        && let Some(parent) = view.ime_parent
    {
        return Ok(Answer::new(parent.0));
    }
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
    Ok(Answer::new(parent_answer(window.family, window.style)))
}

/// `GetDlgCtrlID`。
///
/// # Errors
///
/// メニューを持つ親の無いウィンドウと、他のスレッドの既定の IME のウィンドウ、文字の入力のためのウィンドウ。
///
/// # 契約
/// - 後: 子はその番号、親の無いウィンドウと呼んだスレッドの既定の IME のウィンドウ (guest/dlgplain.golden の after) は 0 (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(a_child_has_its_id) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgplain::the_default_host_matches_windows)
pub fn get_dlg_ctrl_id(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if own_ime(&view, hwnd)? && view.ime_parent.is_some() {
        return Ok(Answer::new(0));
    }
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
    if listed(window.family) && view.menus.has(hwnd) {
        return Err(Halt::Refused(Case::from(User32Case::TopLevelMenuAsId)));
    }
    Ok(Answer::new(id_word(window.family)))
}
