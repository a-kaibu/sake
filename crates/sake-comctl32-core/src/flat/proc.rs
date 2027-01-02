//! `InitializeFlatSB` がウィンドウの手続きを差し替える手続き。

use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::calls::{Flat, Flats, Request, Told, mismatched};
use super::{Forward, Sent, WM_NCCALCSIZE, forward};
use crate::cases::Comctl32Case;

/// 元の手続きを呼んだ続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Forwarding {
    /// 戻りをそのまま返す。
    Plain,
    /// `WM_NCCALCSIZE` の後、新しいウィンドウの長方形を wParam 0 で渡し直す。
    Proposed(Sizing),
    /// 渡し直した `WM_NCCALCSIZE` が戻った。
    Client(Sizing),
}

/// `WM_NCCALCSIZE` を元の手続きへ渡している途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sizing {
    /// ウィンドウ。
    hwnd: Hwnd,
    /// 元の手続き。
    old: u32,
    /// `NCCALCSIZE_PARAMS` の番地。
    params: u32,
    /// 新しいウィンドウの長方形 (渡す前の一つ目の長方形)。
    proposed: [u32; 4],
}

/// 平らなスクロールバーの手続き。元の手続きへ同じ引数で渡してその答えを返す。
///
/// wParam 1 の `WM_NCCALCSIZE` の後は、新しいウィンドウの
/// 長方形を wParam 0 でもう一度渡し、戻った長方形を `NCCALCSIZE_PARAMS` の一つ目に書いてその答えを返す。`WM_NCDESTROY` では差し替えの記録を
/// 捨てる。wParam が 1 でない `WM_NCCALCSIZE` は扱わない。
pub struct FlatProc;

impl Operation for FlatProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = Forwarding;

    fn start(mut state: Flats<'_>, (hwnd, message, wparam, lparam): Self::Args) -> Result<Step<Request, Self::Next>, Halt> {
        let (wparam, lparam) = (wparam.0, lparam.value);
        let Flat { old, adjusted, active: _, props: _ } = state.windows.get(&hwnd).copied().ok_or(Halt::Broken(sake_core::end::Broken::State("平らなスクロールバーの元の手続きが無い")))?;
        // WM_NCCALCSIZE の wParam は真偽で、32 ビットに収まらない値は 1 でないので扱わない。
        let sent = Sent { message: message.0, wparam: match u32::try_from(wparam) {
            Ok(word) => word,
            Err(core::num::TryFromIntError { .. }) => u32::MAX,
        } };
        let next = match forward(sent, adjusted).ok_or(Halt::Refused(Comctl32Case::FlatMessage.into()))? {
            Forward::Twice => {
                let params = u32::try_from(lparam).map_err(|_| Halt::Refused(Comctl32Case::FlatMessage.into()))?;
                let proposed = state.guest.words::<4>(Va::new(params))?;
                Forwarding::Proposed(Sizing { hwnd, old, params, proposed })
            }
            Forward::Last => {
                state.windows.remove(&hwnd);
                Forwarding::Plain
            }
            Forward::Plain => Forwarding::Plain,
        };
        let args = vec![Argument::Value(hwnd.0), Argument::Value(message.0), Argument::LongPtr(wparam), Argument::LongPtr(lparam)];
        Ok(Step::Ask(Request::Call(Invoke { target: old, args }), next))
    }

    fn resume(mut state: Flats<'_>, next: Forwarding, reply: Told) -> Result<Step<Request, Self::Next>, Halt> {
        let Told::Returned(returned) = reply else { return Err(mismatched()) };
        match next {
            Forwarding::Plain => Ok(Step::Done(Answer::new(returned.value))),
            Forwarding::Proposed(sizing) => {
                let block = sizing.proposed.iter().flat_map(|word| word.to_le_bytes()).collect();
                let args = vec![Argument::Value(sizing.hwnd.0), Argument::Value(WM_NCCALCSIZE), Argument::Value(0), Argument::Block(block)];
                Ok(Step::Ask(Request::Call(Invoke { target: sizing.old, args }), Forwarding::Client(sizing)))
            }
            Forwarding::Client(sizing) => {
                let client = returned.blocks.first().ok_or(Halt::Broken(sake_core::end::Broken::State("WM_NCCALCSIZE の長方形")))?;
                state.guest.write(Va::new(sizing.params), client)?;
                Ok(Step::Done(Answer::new(returned.value)))
            }
        }
    }
}
