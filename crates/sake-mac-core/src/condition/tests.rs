use std::collections::VecDeque;

use proptest::prelude::*;
use crate::time::{Moment, Timespec};

use super::{INITIALIZER, MADE, Queue, Waited, left, made};

proptest! {
    #[test]
    fn only_made_conditions_are_known(word in prop_oneof![Just(MADE), Just(INITIALIZER), any::<u64>()]) {
        prop_assert_eq!(made(word.to_le_bytes()), word == MADE || word == INITIALIZER);
    }

    /// 起こす順を列で数える書き方と比べる。
    #[test]
    fn waiters_wake_in_order(count in 0_u64..8, signals in 0_usize..10, all in any::<bool>()) {
        let mut queue = Queue::default();
        let mut line: VecDeque<u64> = (0..count).collect();
        for thread in &line {
            queue.wait(*thread);
        }
        let mut woken = Vec::new();
        for _ in 0..signals {
            queue.signal();
            woken.extend(line.pop_front());
        }
        if all {
            queue.broadcast();
            woken.extend(std::mem::take(&mut line));
        }
        for thread in 0..count {
            let expected = woken.contains(&thread).then_some(Waited::Woken);
            prop_assert_eq!(queue.answer(thread, false), expected);
            prop_assert_eq!(queue.answer(thread, false), None);
        }
        for thread in line {
            prop_assert_eq!(queue.answer(thread, true), Some(Waited::Expired));
        }
        prop_assert!(queue.idle());
    }

    #[test]
    fn a_deadline_is_counted_from_now(now in 0_u64..4_000_000_000, micros in 0_u32..1_000_000, ahead in -5_000_000_i64..5_000_000) {
        let moment = Moment { seconds: now, microseconds: micros };
        let present = i128::from(now).saturating_mul(1_000_000_000).saturating_add(i128::from(micros).saturating_mul(1000));
        let at = present.saturating_add(i128::from(ahead));
        let seconds = i64::try_from(at.div_euclid(1_000_000_000)).unwrap();
        let nanoseconds = i64::try_from(at.rem_euclid(1_000_000_000)).unwrap();
        prop_assert_eq!(left(Timespec { seconds, nanoseconds }, moment), Some(u64::try_from(ahead.max(0)).unwrap()));
        prop_assert_eq!(left(Timespec { seconds, nanoseconds: 1_000_000_000 }, moment), None);
        prop_assert_eq!(left(Timespec { seconds, nanoseconds: -1 }, moment), None);
    }
}
