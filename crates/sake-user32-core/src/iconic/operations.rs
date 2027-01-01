//! OpenIcon と CloseWindow: 最小化と元に戻すことの列を頼む (Windows 実機 guest/minimize.golden)。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Iconics, refused};
use crate::cases::User32Case;
use crate::stray::{Strays, missing};
use crate::window::Window;
use crate::windows::Windows;

/// OpenIcon と CloseWindow の状態。
pub struct Iconizing<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 最小化の控え。
    pub iconics: &'a Iconics,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// DLL がする列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Iconize {
    /// SW_RESTORE と同じ列で元に戻し、TRUE を返す。
    Restore(Hwnd),
    /// SW_SHOWMINIMIZED と同じ列で最小化し、TRUE を返す。
    Minimize(Hwnd),
}

impl Ask for Iconize {
    type Reply = ();
}

/// 呼んだスレッドのウィンドウ `hwnd`。無いウィンドウは `Err` の答え。
fn own<'a>(view: &Iconizing<'a>, hwnd: Hwnd) -> Result<Result<&'a Window, Answer>, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE).map(Err) };
    if window.thread != view.thread {
        return Err(refused(User32Case::OtherThreadsWindow));
    }
    Ok(Ok(window))
}

/// `OpenIcon` (`CLOSE` が偽) と `CloseWindow` (`CLOSE` が真)。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ。OpenIcon は見えないウィンドウ、CloseWindow は最小化したウィンドウも
/// - 後: OpenIcon は最小化していれば元に戻す列を頼み、していなければ何も送らず TRUE。CloseWindow は最小化する列を頼む。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(only_a_minimized_window_is_restored) @test(a_minimized_window_is_not_minimized_again) @test(sake::guests minimize::the_default_host_matches_windows)
pub struct Iconizer<const CLOSE: bool>;

impl<const CLOSE: bool> Operation for Iconizer<CLOSE> {
    type Args = (Hwnd,);
    type State<'a> = Iconizing<'a>;
    type Ask = Iconize;
    type Next = ();

    fn start(view: Iconizing<'_>, (hwnd,): (Hwnd,)) -> Result<Step<Iconize, ()>, Halt> {
        let window = match own(&view, hwnd)? {
            Ok(window) => window,
            Err(answer) => return Ok(Step::Done(answer)),
        };
        let minimized = view.iconics.minimized(hwnd);
        if CLOSE {
            return if minimized { Err(refused(User32Case::MinimizedWindow)) } else { Ok(Step::Ask(Iconize::Minimize(hwnd), ())) };
        }
        if !window.visible() {
            return Err(refused(User32Case::RestoreOtherForm));
        }
        Ok(if minimized { Step::Ask(Iconize::Restore(hwnd), ()) } else { Step::Done(Answer::new(TRUE)) })
    }

    fn resume(_: Iconizing<'_>, (): (), (): ()) -> Result<Step<Iconize, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}

/// `OpenIcon`。
pub type OpenIcon = Iconizer<false>;
/// `CloseWindow`。
pub type CloseWindow = Iconizer<true>;
