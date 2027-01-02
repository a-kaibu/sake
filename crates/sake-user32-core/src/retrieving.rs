//! GetMessageA・GetMessageW・PeekMessageA・PeekMessageW の呼び方の確かめ (Windows 実機 guest/msgwide.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::{Broken, Case};
use sake_winapi::args::{Flags, Hwnd, MessageNumber};
use sake_winapi::portable::MsgAt;
use sake_winapi::step::{Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::changes::MessageRange;
use crate::msgfilter::{Filter, Target};
use crate::windows::Windows;

/// hwnd の -1 (スレッドへのメッセージだけ)。
pub const THREAD_ONLY: u32 = 0xFFFF_FFFF;
/// PM_REMOVE。
const PM_REMOVE: u32 = 0x0001;
/// PM_NOYIELD (譲るかどうかで、取り出すものは変わらない)。
const PM_NOYIELD: u32 = 0x0002;

/// 取り出し方の状態。
pub struct Looking<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
}

/// 取り出した後のメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 列に残す。
    Left,
    /// 列から取り除く。
    Removed,
}

/// 取り出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// 無ければ待つ (GetMessage)。
    Block,
    /// 無ければ 0 を返す (PeekMessage)。
    Poll(Taken),
}

/// 呼び方が無効なウィンドウのときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// GetMessage の -1。
    Error,
    /// PeekMessage の FALSE。
    Nothing,
}

/// DLL への頼み。どちらも戻らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// 無効なウィンドウの最後のエラーで答える (既定の IME のウィンドウは止まる)。
    Missing {
        /// 渡したハンドル。
        hwnd: u32,
        /// 答え。
        answer: Failed,
    },
    /// 取り出す。
    Take {
        /// MSG の番地。
        out: MsgAt,
        /// 選び方。
        filter: Filter,
        /// 取り出し方。
        wait: Wait,
    },
}

impl Ask for Lookup {
    type Reply = ();
}

impl Looking<'_> {
    fn take(&self, out: MsgAt, hwnd: Hwnd, range: MessageRange, (wait, failed): (Wait, Failed)) -> Step<Lookup, ()> {
        let target = match hwnd.0 {
            0 => Target::Any,
            THREAD_ONLY => Target::Thread,
            _ if self.windows.get(&hwnd).is_some() => Target::Window(hwnd),
            other => return Step::Ask(Lookup::Missing { hwnd: other, answer: failed }, ()),
        };
        Step::Ask(Lookup::Take { out, filter: Filter::new(target, range), wait }, ())
    }
}

/// `GetMessage(lpMsg, hWnd, wMsgFilterMin, wMsgFilterMax)`。
///
/// # 契約
/// - 後: 無効なウィンドウは -1 の答えを DLL へ頼み、他は取り出す (無ければ待つ) ことを頼む @test(the_window_argument_picks_the_target) @test(sake::guests msgwide::the_default_host_matches_windows)
pub struct GetMessage;

impl Operation for GetMessage {
    type Args = (MsgAt, Hwnd, MessageNumber, MessageNumber);
    type State<'a> = Looking<'a>;
    type Ask = Lookup;
    type Next = ();

    fn start(view: Looking<'_>, (out, hwnd, first, last): Self::Args) -> Result<Step<Lookup, ()>, Halt> {
        Ok(view.take(out, hwnd, MessageRange { first: first.0, last: last.0 }, (Wait::Block, Failed::Error)))
    }

    fn resume(_: Looking<'_>, (): (), (): ()) -> Result<Step<Lookup, ()>, Halt> {
        Err(Halt::Broken(Broken::State("GetMessage は頼みから戻らない")))
    }
}

/// `PeekMessage(lpMsg, hWnd, wMsgFilterMin, wMsgFilterMax, wRemoveMsg)`。
///
/// # 契約
/// - 拒む: PM_QS_* の指定なら `End`
/// - 後: 無効なウィンドウは FALSE の答えを DLL へ頼み、他は (PM_REMOVE なら取り除いて) 取り出し無ければ 0 を頼む @test(the_window_argument_picks_the_target) @test(sake::guests msgwide::the_default_host_matches_windows)
pub struct PeekMessage;

impl Operation for PeekMessage {
    type Args = (MsgAt, Hwnd, MessageNumber, MessageNumber, Flags);
    type State<'a> = Looking<'a>;
    type Ask = Lookup;
    type Next = ();

    fn start(view: Looking<'_>, (out, hwnd, first, last, flags): Self::Args) -> Result<Step<Lookup, ()>, Halt> {
        if flags.0 & !(PM_REMOVE | PM_NOYIELD) != 0 {
            return Err(Halt::Refused(Case::from(User32Case::QueueStatusFilter)));
        }
        let taken = if flags.0 & PM_REMOVE != 0 { Taken::Removed } else { Taken::Left };
        Ok(view.take(out, hwnd, MessageRange { first: first.0, last: last.0 }, (Wait::Poll(taken), Failed::Nothing)))
    }

    fn resume(_: Looking<'_>, (): (), (): ()) -> Result<Step<Lookup, ()>, Halt> {
        Err(Halt::Broken(Broken::State("PeekMessage は頼みから戻らない")))
    }
}
