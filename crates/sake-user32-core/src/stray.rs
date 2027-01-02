//! ウィンドウの表に無いハンドルの答え。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::FALSE;

use crate::cases::User32Case;
use crate::window::{SHELL, Window};
use crate::windows::Windows;

/// ウィンドウの表に無くても、Windows では本当のウィンドウである番号。
pub trait Handles {
    /// 引き継いだコンボボックスの開く一覧の番号か。
    fn combo_list(&self, hwnd: Hwnd) -> bool;
    /// 既定の IME のウィンドウか、文字の入力のためのウィンドウの番号か。
    fn ime_window(&self, hwnd: Hwnd) -> bool;
}

/// コンボボックスの開く一覧の番号を持つ引き継いだ部品。
pub trait ListOwner {
    /// この部品の開く一覧の番号 (コンボボックスでなければ `None`)。
    fn list(&self) -> Option<Hwnd>;
}

/// コンボボックスの開く一覧の番号を知る状態。
pub trait ComboLists {
    /// `hwnd` が開く一覧の番号か。
    fn combo_list(&self, hwnd: Hwnd) -> bool;
}

impl<P: ListOwner> ComboLists for BTreeMap<Hwnd, P> {
    fn combo_list(&self, hwnd: Hwnd) -> bool {
        self.values().any(|part| part.list() == Some(hwnd))
    }
}

/// 既定の IME のウィンドウと文字の入力のためのウィンドウの番号を知る状態。
pub trait ImeNumbers {
    /// `hwnd` がそのウィンドウの番号か。
    fn ime_window(&self, hwnd: Hwnd) -> bool;
}

/// 別々の状態から借りた [`Handles`]。
#[derive(Clone, Copy)]
pub struct Strays<'a> {
    /// 引き継いだ部品。
    pub combo: &'a dyn ComboLists,
    /// IME のウィンドウ。
    pub ime: &'a dyn ImeNumbers,
}

impl Handles for Strays<'_> {
    fn combo_list(&self, hwnd: Hwnd) -> bool {
        self.combo.combo_list(hwnd)
    }

    fn ime_window(&self, hwnd: Hwnd) -> bool {
        self.ime.ime_window(hwnd)
    }
}

/// 無いウィンドウ `hwnd` に `value` を返す答え。
///
/// # 契約
/// - 拒む: [`absent`] の拒むハンドル
/// - 後: 最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして `value` @test(only_unknown_handles_are_missing)
pub fn missing(handles: &(impl Handles + ?Sized), hwnd: Hwnd, value: u32) -> Result<Answer, Halt> {
    let error = absent(handles, hwnd).map_err(|case| Halt::Refused(Case::from(case)))?;
    Ok(Answer::fail(error, value))
}

/// 呼んだスレッド `thread` のウィンドウ `hwnd`。無いウィンドウは `Err` の答え (ERROR_INVALID_WINDOW_HANDLE で FALSE)。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウと、[`absent`] の拒むハンドル
/// - 後: 上の通り @test(only_the_calling_threads_window_is_own)
pub fn own_window<'a>(windows: &'a Windows, handles: &(impl Handles + ?Sized), (hwnd, thread): (Hwnd, ThreadId)) -> Result<Result<&'a Window, Answer>, Halt> {
    let Some(window) = windows.get(&hwnd) else { return missing(handles, hwnd, FALSE).map(Err) };
    if window.thread != thread {
        return Err(Halt::Refused(Case::from(User32Case::OtherThreadsWindow)));
    }
    Ok(Ok(window))
}

/// ゲストの作ったウィンドウの表に無いハンドル `hwnd` の最後のエラー。ERROR_INVALID_WINDOW_HANDLE を作るのはここだけ。
///
/// # 契約
/// - 拒む: コンボボックスの開く一覧、シェルのウィンドウ、既定の IME のウィンドウ (その API で使うのを測っていない)
/// - 後: ERROR_INVALID_WINDOW_HANDLE @test(only_unknown_handles_are_missing) @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
pub fn absent(handles: &(impl Handles + ?Sized), hwnd: Hwnd) -> Result<WinError, User32Case> {
    if handles.combo_list(hwnd) {
        Err(User32Case::ComboListWindow)
    } else if hwnd.0 == SHELL {
        Err(User32Case::ShellWindowOtherUse)
    } else if handles.ime_window(hwnd) {
        Err(User32Case::ImeWindowOtherUse)
    } else {
        Ok(WinError::INVALID_WINDOW_HANDLE)
    }
}
