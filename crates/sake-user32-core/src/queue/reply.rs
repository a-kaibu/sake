//! ReplyMessage: 別のスレッドから送られたメッセージの手続きの中で、返る前に送り手へ答える。
//!
//! まだ答えていない一番内側の送り手へ答えて TRUE。手続きの戻り値は使わない。送られた手続きの外か、もう答えていれば FALSE。
//! SendNotifyMessageA で送られた手続きの中は測っていない。最後のエラーは変えない (guest/queuestat.golden・msgstate.golden)。

use kome::ThreadId;
use sake_core::end::Case;
use sake_winapi::args::Param;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Queues, Sender};
use crate::cases::User32Case;

#[cfg(test)]
mod tests;

/// 送り手へ答える状態。
pub trait Replying {
    /// スレッド `thread` の一番内側の送り手を答えたとして返す。送り手が無いか、もう答えていれば `None`。
    fn reply(&mut self, thread: ThreadId) -> Option<Sender>;
}

impl<S> Replying for Queues<S> {
    fn reply(&mut self, thread: ThreadId) -> Option<Sender> {
        self.get_mut(&thread).and_then(|queue| queue.replying.reply())
    }
}

/// ReplyMessage の借りる状態。
pub struct View<'a> {
    /// 列。
    pub queues: &'a mut dyn Replying,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 送り手に答えを書いて起こす頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wake {
    /// 送り手。
    pub sender: ThreadId,
    /// 答え。
    pub result: u32,
}

impl Ask for Wake {
    type Reply = ();
}

/// `ReplyMessage`。
pub struct ReplyMessage;

impl Operation for ReplyMessage {
    type Args = (Param,);
    type State<'a> = View<'a>;
    type Ask = Wake;
    type Next = ();

    fn start(view: View<'_>, (result,): (Param,)) -> Result<Step<Wake, ()>, Halt> {
        match view.queues.reply(view.thread) {
            None => Ok(Step::Done(Answer::new(FALSE))),
            Some(Sender::Notify) => Err(Halt::Refused(Case::from(User32Case::ReplyToNotify))),
            Some(Sender::Waiting(sender)) => Ok(Step::Ask(Wake { sender, result: result.0 }, ())),
        }
    }

    fn resume(_: View<'_>, (): (), (): ()) -> Result<Step<Wake, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
