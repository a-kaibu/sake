use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_timer_counts_down_and_rings(start in 0u64..1 << 40, value in 1_000u64..1 << 40, every in 0u64..1 << 30, late in 0u64..1 << 40) {
        let mut timer = Timer::OFF;
        prop_assert_eq!(timer.set(start, Setting { value, every }), Setting::default());
        prop_assert_eq!(timer.get(start), Setting { value, every });
        prop_assert!(!timer.ring(start.saturating_add(value).saturating_sub(1)));
        let first = start.saturating_add(value);
        let now = first.saturating_add(late);
        prop_assert_eq!(timer.get(now).value, 1_000);
        prop_assert!(timer.ring(now));
        match timer.deadline() {
            None => prop_assert_eq!(every, 0),
            Some(next) => {
                prop_assert!(next > now && next.saturating_sub(now) <= every);
                prop_assert_eq!(next.saturating_sub(first).checked_rem(every), Some(0));
            }
        }
        prop_assert_eq!(timer.set(now, Setting::default()).every, every);
        prop_assert_eq!(timer, Timer::OFF);
    }

    #[test]
    fn alarm_answers_in_whole_seconds(seconds in 1u32..1000, passed in 0u64..1000 * SECOND) {
        let mut timer = Timer::OFF;
        prop_assert_eq!(timer.alarm(0, seconds), 0);
        let left = u64::from(seconds).saturating_mul(SECOND).saturating_sub(passed).max(1_000);
        let answer = timer.alarm(passed, 0);
        prop_assert!(answer >= 1);
        prop_assert!(answer.saturating_mul(SECOND).saturating_add(SECOND / 2) > left && answer.saturating_sub(1).saturating_mul(SECOND) < left);
        prop_assert_eq!(timer.deadline(), None);
    }
}
