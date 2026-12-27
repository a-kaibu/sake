use proptest::prelude::*;
use sake_winapi::step::Answer;

use super::{get_message_extra_info, get_message_pos, get_message_time, in_send_message};
use crate::queue::Last;

fn answered(found: Result<Answer, sake_winapi::step::Halt>, expected: u32) -> bool {
    found.is_ok_and(|answer| answer == Answer::new(expected))
}

proptest! {
    #[test]
    fn the_last_values_are_answered((time, pos, extra) in any::<(u32, u32, u32)>(), replying in any::<bool>()) {
        let last = Last { time, pos, extra };
        prop_assert!(answered(get_message_time(last, ()), time));
        prop_assert!(answered(get_message_pos(last, ()), pos));
        prop_assert!(answered(get_message_extra_info(last, ()), extra));
        prop_assert!(answered(in_send_message(replying, ()), u32::from(replying)));
    }
}
