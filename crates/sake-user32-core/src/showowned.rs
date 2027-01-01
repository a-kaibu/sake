//! ShowOwnedPopups (Windows 実機 guest/showowned.golden)。
//!
//! 持たれるウィンドウへ前から順に WM_SHOWWINDOW (lParam は SW_PARENTCLOSING か SW_PARENTOPENING) を送る。隠すときは見えるものへ、
//! 見せるときは持ち主の都合で隠したものへ送る。隠すか見せるのは DefWindowProc。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_winapi::args::{Bool32, Hwnd};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::fronting::owned_by;
use crate::inquiry::owner;
use crate::marks::WindowMarks;
use crate::stray::{Strays, own_window};
use crate::windows::Windows;

/// 持ち主の都合で隠す時の WM_SHOWWINDOW の lParam。
pub const SW_PARENTCLOSING: u32 = 1;
/// 持ち主の都合で見せる時の WM_SHOWWINDOW の lParam。
pub const SW_PARENTOPENING: u32 = 3;

/// ShowOwnedPopups の状態。
pub struct Popups<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 前から順の重なり。
    pub order: &'a [Hwnd],
    /// ウィンドウの印。
    pub marks: &'a WindowMarks,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// DLL が送る知らせ: `targets` へ順に WM_SHOWWINDOW (`opening` なら見せる) を送り、TRUE を返す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notify {
    /// 送るウィンドウ (送る順)。
    pub targets: Vec<Hwnd>,
    /// 見せる知らせか。
    pub opening: bool,
}

impl Ask for Notify {
    type Reply = ();
}

/// `ShowOwnedPopups(hwnd, show)`。
///
/// # 契約
/// - 後: 無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE。他は上の順で知らせを頼んで TRUE。送るものが無ければ何も送らず TRUE @test(only_the_owned_are_told) @test(sake::guests showowned::the_default_host_matches_windows)
pub struct ShowOwnedPopups;

impl Operation for ShowOwnedPopups {
    type Args = (Hwnd, Bool32);
    type State<'a> = Popups<'a>;
    type Ask = Notify;
    type Next = ();

    fn start(view: Popups<'_>, (hwnd, show): Self::Args) -> Result<Step<Notify, ()>, Halt> {
        if let Err(answer) = own_window(view.windows, &view.strays, (hwnd, view.thread))? {
            return Ok(Step::Done(answer));
        }
        let opening = show.0 != 0;
        let owner_of = |at: Hwnd| view.windows.get(&at).and_then(|window| owner(window.family));
        let targets: Vec<Hwnd> = owned_by(view.order, hwnd, owner_of)
            .into_iter()
            .filter(|target| if opening { view.marks.hidden_by_owner(*target) } else { view.windows.get(target).is_some_and(crate::window::Window::visible) })
            .collect();
        Ok(if targets.is_empty() { Step::Done(Answer::new(TRUE)) } else { Step::Ask(Notify { targets, opening }, ()) })
    }

    fn resume(_: Popups<'_>, (): (), (): ()) -> Result<Step<Notify, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
