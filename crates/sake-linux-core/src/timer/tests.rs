// (値の範囲は、足しても掛けても溢れない大きさに絞ってある)
#![allow(clippy::arithmetic_side_effects)]

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_timer_counts_down_and_rings(start in 0u64..1 << 40, value in 1_000u64..1 << 40, every in 0u64..1 << 30, late in 0u64..1 << 40) {
        let mut timer = Timer::OFF;
        prop_assert_eq!(timer.set(start, Setting { value, every }), Setting::default());
        prop_assert_eq!(timer.get(start), Setting { value, every });
        prop_assert!(!timer.ring(start + value - 1));
        let now = start + value + late;
        prop_assert_eq!(timer.get(now).value, 1_000);
        prop_assert!(timer.ring(now));
        match timer.deadline() {
            None => prop_assert_eq!(every, 0),
            Some(next) => {
                prop_assert!(next > now && next - now <= every);
                prop_assert_eq!((next - start - value) % every, 0);
            }
        }
        prop_assert_eq!(timer.set(now, Setting::default()).every, every);
        prop_assert_eq!(timer, Timer::OFF);
    }

    #[test]
    fn alarm_answers_in_whole_seconds(seconds in 1u32..1000, passed in 0u64..1000 * SECOND) {
        let mut timer = Timer::OFF;
        prop_assert_eq!(timer.alarm(0, seconds), 0);
        let left = (u64::from(seconds) * SECOND).saturating_sub(passed).max(1_000);
        let answer = timer.alarm(passed, 0);
        prop_assert!(answer >= 1);
        prop_assert!(answer * SECOND + SECOND / 2 > left && answer.saturating_sub(1) * SECOND < left);
        prop_assert_eq!(timer.deadline(), None);
    }
}
