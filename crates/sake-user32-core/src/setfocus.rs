//! SetFocus (Windows 実機 guest/nullfocus.golden・maxbar.golden・childnest.golden)。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::focus::{Way, way};
use crate::iconic::Iconics;
use crate::styles::WS_DISABLED;
use crate::windows::Windows;

/// SetFocus の状態。
pub struct Focusing<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 最小化してあるウィンドウ。
    pub iconics: &'a Iconics,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだスレッドのフォーカス。
    pub focus: Option<Hwnd>,
    /// 活性のウィンドウ。
    pub active: Option<Hwnd>,
}

/// DLL への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// フォーカスを外す (SetFocus(NULL))。
    Release,
    /// 呼んだスレッドの待ち行列を、無ければ作る。
    Queue,
    /// 活性のウィンドウの中の `hwnd` へ移し、前のフォーカスを答える。
    Within {
        /// 移す先。
        hwnd: Hwnd,
    },
    /// 先に `top` を活性にしてから、`hwnd` へ移す。
    Activate {
        /// 親を辿った先のウィンドウ。
        top: Hwnd,
        /// 移す先。
        hwnd: Hwnd,
    },
}

impl Ask for Move {
    type Reply = ();
}

/// 途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 待ち行列を作った後、`hwnd` への道を決める。
    Aiming(Hwnd),
    /// 戻らない頼みを待つ。
    Leaving,
}

/// `hwnd` から親を辿った先のウィンドウと、辿ったウィンドウに WS_DISABLED があるか。
///
/// # 契約
/// - 後: 子でないウィンドウか、表に無い親の下の子に着く。無効は途中の全ての様式の WS_DISABLED @test(the_top_and_the_disabled_follow_the_parents)
#[must_use]
pub fn ascend(windows: &Windows, hwnd: Hwnd) -> (Hwnd, Reach) {
    let (mut top, mut reach) = (hwnd, Reach::Enabled);
    let mut at = Some(hwnd);
    while let Some(hwnd) = at {
        let Some(window) = windows.get(&hwnd) else { break };
        top = hwnd;
        if window.style & WS_DISABLED != 0 {
            reach = Reach::Disabled;
        }
        at = windows.parent_of(hwnd);
    }
    (top, reach)
}

/// 辿った道に無効のウィンドウがあるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 全て有効。
    Enabled,
    /// 無効がある。
    Disabled,
}

impl Focusing<'_> {
    /// 待ち行列ができた後の道。
    fn aim(&self, hwnd: Hwnd) -> Result<Step<Move, Next>, Halt> {
        let (top, reach) = ascend(self.windows, hwnd);
        let way = way(self.focus, self.active, hwnd, top);
        if way == Way::Kept {
            return Ok(Step::Done(Answer::new(hwnd.0)));
        }
        // 無効のウィンドウかその子孫には移さず、NULL と ERROR_INVALID_PARAMETER (guest/maxbar.golden の focus_child・focus_owner)。
        if reach == Reach::Disabled {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        }
        if self.iconics.minimized(top) {
            return Err(Halt::Refused(Case::from(User32Case::MinimizedWindow)));
        }
        let ask = if way == Way::Within { Move::Within { hwnd } } else { Move::Activate { top, hwnd } };
        Ok(Step::Ask(ask, Next::Leaving))
    }
}

/// `SetFocus(hWnd)`。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、最小化したウィンドウの中なら `End`
/// - 後: NULL ならフォーカスを外す。他は待ち行列を作ってから、もうフォーカスがあればそのハンドル、WS_DISABLED のウィンドウかその子孫なら NULL と ERROR_INVALID_PARAMETER、他は活性のウィンドウの中なら移し、そうでなければ先に活性にする @test(the_way_follows_the_focus_and_the_active_window) @test(sake::guests maxbar::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
pub struct SetFocus;

impl Operation for SetFocus {
    type Args = (Hwnd,);
    type State<'a> = Focusing<'a>;
    type Ask = Move;
    type Next = Next;

    fn start(view: Focusing<'_>, (hwnd,): Self::Args) -> Result<Step<Move, Next>, Halt> {
        if hwnd.0 == 0 {
            return Ok(Step::Ask(Move::Release, Next::Leaving));
        }
        let refused = |case: User32Case| Halt::Refused(Case::from(case));
        let window = view.windows.get(&hwnd).ok_or(refused(User32Case::MissingWindow))?;
        if window.thread != view.thread {
            return Err(refused(User32Case::OtherThreadsWindow));
        }
        Ok(Step::Ask(Move::Queue, Next::Aiming(hwnd)))
    }

    fn resume(view: Focusing<'_>, next: Next, (): ()) -> Result<Step<Move, Next>, Halt> {
        match next {
            Next::Aiming(hwnd) => view.aim(hwnd),
            Next::Leaving => Err(Halt::Broken(Broken::State("SetFocus は頼みから戻らない"))),
        }
    }
}
