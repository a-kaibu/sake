//! ReplyMessage の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_winapi::args::Param;
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{ReplyMessage, Replying, View, Wake};
use crate::queue::Sender;
use crate::testing::thread_of;

struct Waiting(Option<Sender>);

impl Replying for Waiting {
    fn reply(&mut self, _: ThreadId) -> Option<Sender> {
        self.0.take()
    }
}

fn start(queues: &mut Waiting, result: u32) -> Result<Step<Wake, ()>, Halt> {
    ReplyMessage::start(View { queues, thread: thread_of(1) }, (Param(result),))
}

proptest! {
    /// 待つ送り手には答えを一度だけ書いて TRUE、二度目と送り手の無いときは FALSE。通知の送り手は扱わない。
    #[test]
    fn a_waiting_sender_is_answered_once(result in any::<u32>(), sender in 2_u32..100) {
        let mut queues = Waiting(Some(Sender::Waiting(thread_of(sender))));
        let wake = Wake { sender: thread_of(sender), result };
        prop_assert_eq!(start(&mut queues, result).ok(), Some(Step::Ask(wake, ())));
        let resumed = ReplyMessage::resume(View { queues: &mut queues, thread: thread_of(1) }, (), ());
        prop_assert!(matches!(resumed, Ok(Step::Done(answer)) if answer.value == TRUE));
        prop_assert!(matches!(start(&mut queues, result), Ok(Step::Done(answer)) if answer.value == FALSE && answer.error.is_none()));
        let mut notified = Waiting(Some(Sender::Notify));
        prop_assert!(matches!(start(&mut notified, result), Err(Halt::Refused(_))));
    }
}
