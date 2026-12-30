//! メッセージを重ねた手続きへ順に渡す (`SubclassProc`・`DefSubclassProc`)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Request, Sent, Subclasses, Told, mismatched};

/// `WM_NCDESTROY`。
const WM_NCDESTROY: u32 = 0x82;

/// メッセージがどこから来たか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Arriving {
    /// 届いたメッセージを最初の手続きへ渡す。`bool` は `WM_NCDESTROY` か。
    Arrived(bool),
    /// `DefSubclassProc` が、番号の手続きの次へ渡す。
    Passed(u32),
}

/// 渡す途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Delivering {
    /// 引数を確かめた。
    Passing(Sent, Arriving),
    /// 手続きを呼んだ。
    Calling(Sent, Arriving),
    /// 元の手続きに戻そうとした。
    Releasing {
        /// メッセージ。
        sent: Sent,
        /// 手続きの答え。
        value: u32,
        /// 書き戻す写し (無ければ空)。
        copy: Vec<u8>,
    },
    /// 写しを書き戻した。値は手続きの答え。
    Writing(u32),
}

type Delivery = Result<Step<Request, Delivering>, Halt>;

/// 重ねた手続きの入口。新しい順に呼ぶ。
pub struct SubclassProc;

impl Operation for SubclassProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
    type State<'a> = Subclasses<'a>;
    type Ask = Request;
    type Next = Delivering;

    fn start(_: Subclasses<'_>, args: Self::Args) -> Delivery {
        let sent = Sent::new(args);
        let arriving = Arriving::Arrived(sent.number().0 == WM_NCDESTROY);
        Ok(Step::Ask(Request::Pass(sent), Delivering::Passing(sent, arriving)))
    }

    fn resume(state: Subclasses<'_>, next: Delivering, reply: Told) -> Delivery {
        resume(state, next, reply)
    }
}

/// `DefSubclassProc(ウィンドウ, メッセージ, WPARAM, LPARAM)`。呼んでいる手続きの次へ渡す。そのウィンドウの手続きを呼んでいない所
/// (手続きの外、重ねていないウィンドウ) は 0 で、何も呼ばない。
pub struct DefSubclassProc;

impl Operation for DefSubclassProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
    type State<'a> = Subclasses<'a>;
    type Ask = Request;
    type Next = Delivering;

    fn start(state: Subclasses<'_>, args: Self::Args) -> Delivery {
        let sent = Sent::new(args);
        let Some(after) = state.windows.get(&sent.hwnd).and_then(|record| record.running.last().copied()) else { return Ok(Step::Done(Answer::new(0))) };
        Ok(Step::Ask(Request::Pass(sent), Delivering::Passing(sent, Arriving::Passed(after))))
    }

    fn resume(state: Subclasses<'_>, next: Delivering, reply: Told) -> Delivery {
        resume(state, next, reply)
    }
}

/// 続きを一手進める。
fn resume(state: Subclasses<'_>, next: Delivering, reply: Told) -> Delivery {
    match (next, reply) {
        (Delivering::Passing(sent, arriving), Told::Passed) => {
            let record = state.windows.get_mut(&sent.hwnd).ok_or(Halt::Broken(sake_core::end::Broken::State("手続きを重ねた記録が無い")))?;
            let after = match arriving {
                Arriving::Arrived(_) => None,
                Arriving::Passed(after) => Some(after),
            };
            let (target, link) = if let Some(link) = record.chain.older(after) {
                record.running.push(link.serial);
                (link.proc, Some((link.id, link.data)))
            } else {
                record.running.push(0);
                (record.old, None)
            };
            Ok(Step::Ask(Request::Call { target, sent, link }, Delivering::Calling(sent, arriving)))
        }
        (Delivering::Calling(sent, arriving), Told::Returned(returned)) => {
            if let Some(record) = state.windows.get_mut(&sent.hwnd) {
                record.running.pop();
            }
            // 写しの中身があるのは、32 ビットの手続きを呼んだときだけ。
            let copy = returned.blocks.into_iter().next().absent(Absent::PastEnd, Vec::new());
            if arriving == Arriving::Arrived(true) {
                state.windows.remove(&sent.hwnd);
            } else if let Some(release) = state.releasing(sent.hwnd) {
                return Ok(Step::Ask(release, Delivering::Releasing { sent, value: returned.value, copy }));
            }
            Ok(written_back(sent, returned.value, copy))
        }
        (Delivering::Releasing { sent, value, copy }, Told::Restored(restored)) => {
            if restored {
                state.windows.remove(&sent.hwnd);
            }
            Ok(written_back(sent, value, copy))
        }
        (Delivering::Writing(value), Told::Written) => Ok(Step::Done(Answer::new(value))),
        (Delivering::Passing(..) | Delivering::Calling(..) | Delivering::Releasing { .. } | Delivering::Writing(_), _) => Err(mismatched()),
    }
}

/// 写しがあれば書き戻してから、手続きの答え `value` を返す。
fn written_back(sent: Sent, value: u32, copy: Vec<u8>) -> Step<Request, Delivering> {
    if copy.is_empty() {
        Step::Done(Answer::new(value))
    } else {
        Step::Ask(Request::WriteBack { sent, bytes: copy }, Delivering::Writing(value))
    }
}
