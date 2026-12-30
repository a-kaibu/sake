use proptest::prelude::*;
use sake_winapi::args::Reserved;
use sake_winapi::step::{Answer, Halt};

use super::{get_message_extra_info, get_message_pos, get_message_time, in_send_message, in_send_message_ex};
use crate::queue::{Last, SenderKind};

fn answered(found: Result<Answer, sake_winapi::step::Halt>, expected: u32) -> bool {
    found.is_ok_and(|answer| answer == Answer::new(expected))
}

proptest! {
    #[test]
    fn the_extended_answer_follows_the_sender(replied in any::<bool>(), kind in 0_u8..4, reserved in any::<u32>()) {
        let sender = [None, Some(SenderKind::Notify), Some(SenderKind::Waiting), Some(SenderKind::Exited)];
        let innermost = sender.get(usize::from(kind)).copied().flatten().map(|kind| (kind, replied));
        let answer = in_send_message_ex(innermost, (Reserved(reserved),));
        if reserved != 0 {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        } else {
            let flags = match innermost {
                None => 0,
                Some((SenderKind::Notify, _)) => 2,
                Some((SenderKind::Waiting | SenderKind::Exited, false)) => 1,
                Some((SenderKind::Waiting, true)) => 9,
                Some((SenderKind::Exited, true)) => 10,
            };
            prop_assert_eq!(answer, Ok(Answer::new(flags)));
        }
    }

    #[test]
    fn the_last_values_are_answered((time, pos, extra) in any::<(u32, u32, u32)>(), replying in any::<bool>()) {
        let last = Last { time, pos, extra };
        prop_assert!(answered(get_message_time(last, ()), time));
        prop_assert!(answered(get_message_pos(last, ()), pos));
        prop_assert!(answered(get_message_extra_info(last, ()), extra));
        prop_assert!(answered(in_send_message(replying, ()), u32::from(replying)));
    }
}
