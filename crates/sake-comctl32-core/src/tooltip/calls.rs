//! ツールチップの手続き (tooltips_class32。sakecomctl32 の ToolTipProc)。
//!
//! Windows 実機 (guest/tooltip.golden) で測った決まり: 作成は様式を足し、持ち主に WM_NOTIFYFORMAT (NF_QUERY) と
//! WM_QUERYUISTATE を順に送る。大きさ 0 で作ると、重なるウィンドウの最小の追跡の大きさになる。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::error::WinError;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::ToolTip;
use crate::cases::Comctl32Case;

#[cfg(test)]
mod tests;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_QUERYUISTATE: u32 = 0x0129;
const WM_THEMECHANGED: u32 = 0x031A;
const TTM_SETMAXTIPWIDTH: u32 = 0x0418;
/// WM_NOTIFYFORMAT の NF_QUERY。
const NF_QUERY: u32 = 3;

/// 手続きの借りるもの。
pub struct Tips<'a> {
    /// ウィンドウごとの状態。
    pub tips: &'a mut BTreeMap<u32, ToolTip>,
}

/// 手続きが受けたメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Message {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// WPARAM。
    pub wparam: u32,
    /// LPARAM。
    pub lparam: u32,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// ウィンドウの持ち主。
    Owner(Hwnd),
    /// ウィンドウの様式を、ツールチップが持つもの ([`super::worn`]) にする。
    Wear(Hwnd),
    /// DefWindowProcW を呼ぶ。
    Default(Message),
    /// SendMessageW で送る。
    Send(Message),
    /// 最後のエラーを置く。
    LastError(WinError),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Owner`]。持ち主が無ければ `None`。
    Owner(Option<Hwnd>),
    /// [`Request::Wear`]。ウィンドウが無ければ偽。
    Worn(bool),
    /// 呼んだ関数の答え。
    Value(u32),
}

impl Ask for Request {
    type Reply = Told;
}

/// 途中の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 様式を足した。
    Wearing(Message),
    /// 持ち主を尋ねた。
    Owning(Hwnd),
    /// DefWindowProcW を呼んだ。
    Defaulted,
    /// 持ち主に WM_NOTIFYFORMAT を送った。
    Notified(Hwnd),
    /// 持ち主に WM_QUERYUISTATE を送った。
    Queried,
    /// 最後のエラーを置いた。
    Erred,
}

type Procedure = Result<Step<Request, Next>, Halt>;

/// tooltips_class32 の手続き。
pub struct TipProc;

impl Operation for TipProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Tips<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Tips<'_>, (hwnd, number, wparam, lparam): Self::Args) -> Procedure {
        // 32 ビットの呼び出しの引数は下の語が値。
        let message = Message { hwnd, message: number.0, wparam: sake_num::low_word(wparam.0), lparam: sake_num::low_word(lparam.0) };
        match message.message {
            WM_NCCREATE => Ok(Step::Ask(Request::Wear(hwnd), Next::Wearing(message))),
            WM_CREATE => Ok(Step::Ask(Request::Owner(hwnd), Next::Owning(hwnd))),
            WM_NCDESTROY => {
                state.tips.remove(&hwnd.0);
                Ok(Step::Done(Answer::new(0)))
            }
            WM_GETMINMAXINFO | WM_NCCALCSIZE | WM_DESTROY | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW => {
                Ok(Step::Ask(Request::Default(message), Next::Defaulted))
            }
            // SetWindowTheme の知らせの後の最後のエラーは ERROR_INVALID_WINDOW_HANDLE (guest/themepop.golden)。
            WM_THEMECHANGED => Ok(Step::Ask(Request::LastError(WinError::INVALID_WINDOW_HANDLE), Next::Erred)),
            TTM_SETMAXTIPWIDTH => {
                let tip = state.tips.get_mut(&hwnd.0).ok_or(Halt::Refused(Comctl32Case::TooltipWindow.into()))?;
                Ok(Step::Done(Answer::new(tip.limit(message.lparam.cast_signed()).cast_unsigned())))
            }
            _ => Err(Halt::Refused(Comctl32Case::TooltipMessage.into())),
        }
    }

    fn resume(state: Tips<'_>, next: Next, reply: Told) -> Procedure {
        let lacking = || Halt::Refused(Comctl32Case::TooltipWindow.into());
        match (next, reply) {
            (Next::Wearing(message), Told::Worn(true)) => Ok(Step::Ask(Request::Default(message), Next::Defaulted)),
            (Next::Wearing(_), Told::Worn(false)) | (Next::Owning(_), Told::Owner(None)) => Err(lacking()),
            (Next::Owning(hwnd), Told::Owner(Some(owner))) => {
                state.tips.insert(hwnd.0, ToolTip::NEW);
                let message = Message { hwnd: owner, message: WM_NOTIFYFORMAT, wparam: hwnd.0, lparam: NF_QUERY };
                Ok(Step::Ask(Request::Send(message), Next::Notified(owner)))
            }
            (Next::Notified(owner), Told::Value(_)) => {
                let message = Message { hwnd: owner, message: WM_QUERYUISTATE, wparam: 0, lparam: 0 };
                Ok(Step::Ask(Request::Send(message), Next::Queried))
            }
            (Next::Defaulted, Told::Value(value)) => Ok(Step::Done(Answer::new(value))),
            (Next::Queried | Next::Erred, Told::Value(_)) => Ok(Step::Done(Answer::new(0))),
            _ => Err(Halt::Broken(sake_core::end::Broken::State("ツールチップの手続きの頼みと答えが合わない"))),
        }
    }
}
