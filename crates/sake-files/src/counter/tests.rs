use proptest::prelude::*;

use super::{Alarm, Arming, Counter, Counting, Due, MOST, Moment, Remaining, Timeline};
use crate::Refusal;

proptest! {
    #[test]
    fn what_is_added_is_taken_out(initial in any::<u32>(), added in prop::collection::vec(any::<u64>(), 0..8), one in any::<bool>()) {
        let counting = if one { Counting::One } else { Counting::Whole };
        let mut counter = Counter::new(u64::from(initial), counting);
        let mut held = u128::from(initial);
        for value in added {
            let fits = value <= MOST && held.saturating_add(u128::from(value)) <= u128::from(MOST);
            let refused = if value > MOST { Err(Refusal::Invalid) } else { Err(Refusal::WouldBlock) };
            prop_assert_eq!(counter.add(value), if fits { Ok(()) } else { refused });
            if fits {
                held = held.saturating_add(u128::from(value));
            }
            prop_assert_eq!(counter.ready(0).write, held < u128::from(MOST));
        }
        prop_assert_eq!(counter.ready(0).read, held > 0);
        match counter.take() {
            Ok(taken) => prop_assert_eq!(u128::from(taken), if one { 1 } else { held }),
            Err(refusal) => prop_assert_eq!((refusal, held), (Refusal::WouldBlock, 0)),
        }
    }
}

proptest! {
    #[test]
    fn an_alarm_counts_every_passed_time(first in 0_u64..1000, every in 0_u64..100, steps in prop::collection::vec(0_u64..500, 1..8)) {
        let at = |steady| Moment { steady, wall: steady };
        let mut alarm = Alarm::new(Timeline::Steady);
        prop_assert_eq!(alarm.arm(at(0), Arming { due: Due::After(first), every }), Remaining::default());
        let (mut now, mut counted) = (0_u64, 0_u64);
        for step in steps {
            now = now.saturating_add(step);
            alarm.pass(at(now));
            counted = counted.saturating_add(alarm.take());
            let wanted = if now < first { 0 } else { now.saturating_sub(first).checked_div(every).map_or(1, |whole| whole.saturating_add(1)) };
            prop_assert_eq!(counted, wanted);
            let left = alarm.remaining(at(now)).value;
            prop_assert_eq!(left == 0, now >= first && every == 0);
            prop_assert!(every == 0 || now < first || left <= every);
        }
    }
}
