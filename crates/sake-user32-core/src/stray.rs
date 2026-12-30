//! ウィンドウの表に無いハンドルの答え。

#[cfg(test)]
mod tests;

use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;

use crate::cases::User32Case;

/// ウィンドウの表に無くても、Windows では本当のウィンドウである番号。
pub trait Handles {
    /// 引き継いだコンボボックスの開く一覧の番号か。
    fn combo_list(&self, hwnd: Hwnd) -> bool;
    /// 既定の IME のウィンドウか、文字の入力のためのウィンドウの番号か。
    fn ime_window(&self, hwnd: Hwnd) -> bool;
}

/// ゲストの作ったウィンドウの表に無いハンドル `hwnd` の最後のエラー。ERROR_INVALID_WINDOW_HANDLE を作るのはここだけ。
///
/// # 契約
/// - 拒む: コンボボックスの開く一覧と既定の IME のウィンドウ (その API で使うのを測っていない)
/// - 後: ERROR_INVALID_WINDOW_HANDLE @test(only_unknown_handles_are_missing) @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
pub fn absent(handles: &(impl Handles + ?Sized), hwnd: Hwnd) -> Result<WinError, User32Case> {
    if handles.combo_list(hwnd) {
        Err(User32Case::ComboListWindow)
    } else if handles.ime_window(hwnd) {
        Err(User32Case::ImeWindowOtherUse)
    } else {
        Ok(WinError::INVALID_WINDOW_HANDLE)
    }
}
