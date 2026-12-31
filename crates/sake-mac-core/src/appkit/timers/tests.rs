use proptest::prelude::*;

use core::time::Duration;

use super::{Making, Rung, Timers, interval};

fn making(at: u64, seconds: f64, repeats: bool, now: u64) -> Making {
    Making { at, interval: interval(seconds).unwrap(), info: 0, target: 1, selector: 2, repeats, now }
}

proptest! {
    #[test]
    fn an_interval_is_the_seconds_given(millis in 1..100_000_u32, below in -5.0..=0.0_f64) {
        let seconds = f64::from(millis) / 1000.0;
        let mut timers = Timers::default();
        timers.make(making(1, seconds, true, 0));
        timers.make(making(2, seconds, false, 0));
        timers.make(making(3, below, true, 0));
        prop_assert!((timers.get(1).unwrap().seconds() - seconds).abs() < 1e-8);
        prop_assert_eq!(timers.get(2).unwrap().seconds().to_bits(), 0.0_f64.to_bits());
        prop_assert_eq!(timers.get(3).unwrap().seconds().to_bits(), 0.000_1_f64.to_bits());
        prop_assert!(interval(f64::NAN).is_none() && interval(f64::INFINITY).is_none());
    }

    #[test]
    fn only_an_added_timer_fires(repeats in any::<bool>(), now in 0..1_000_000_u64) {
        let mut timers = Timers::default();
        timers.make(making(1, 0.5, repeats, now));
        prop_assert_eq!(timers.deadline(), None);
        prop_assert_eq!(timers.add(1), Some(true));
        prop_assert_eq!(timers.add(1), Some(false));
        prop_assert_eq!(timers.add(9), None);
        prop_assert_eq!(timers.deadline(), Some(now.saturating_add(500_000_000)));
        prop_assert_eq!(timers.invalidate(1), Some(true));
        prop_assert_eq!(timers.invalidate(1), Some(false));
        prop_assert_eq!(timers.invalidate(9), None);
        prop_assert_eq!(timers.due(u64::MAX), None);
        prop_assert!(!timers.get(1).unwrap().valid());
        prop_assert_eq!(timers.add(1), Some(false));
    }

    #[test]
    fn the_earliest_due_timer_fires_first(first in 1..100_u32, second in 1..100_u32, now in 0..200_u32) {
        let mut timers = Timers::default();
        for (at, millis) in [(1, first), (2, second)] {
            timers.make(making(at, f64::from(millis) / 1000.0, false, 0));
            timers.add(at);
        }
        let nanos = u64::from(now).saturating_mul(1_000_000);
        let expected = [(first, 1), (second, 2)].into_iter().filter(|&(millis, _)| millis <= now).min().map(|(_, at)| at);
        prop_assert_eq!(timers.due(nanos), expected);
    }

    #[test]
    fn a_late_timer_keeps_its_beat(millis in 1..1000_u64, late in 0..10_000_000_000_u64) {
        let mut timers = Timers::default();
        let step = millis.saturating_mul(1_000_000);
        timers.make(making(1, Duration::from_millis(millis).as_secs_f64(), true, 0));
        timers.add(1);
        let now = step.saturating_add(late);
        let dropped = timers.fired(Rung { at: 1, now });
        prop_assert!(!dropped);
        let next = timers.deadline().unwrap();
        prop_assert!(next > now && next.saturating_sub(now) <= step.saturating_add(1));
        let whole = next.checked_rem(step).unwrap();
        prop_assert!(whole <= 1 || step.saturating_sub(whole) <= 1);
    }
}

proptest! {
    #[test]
    fn only_common_timers_fire_while_a_panel_runs(seconds in 1_u32..100) {
        let mut timers = Timers::default();
        for at in [1, 2] {
            timers.make(making(at, f64::from(seconds), false, 0));
        }
        prop_assert_eq!(timers.add(1), Some(true));
        prop_assert_eq!(timers.deadline_modal(), None);
        prop_assert_eq!(timers.due_modal(u64::MAX), None);
        prop_assert_eq!(timers.add_common(2), Some(true));
        prop_assert_eq!(timers.deadline_modal(), Some(u64::from(seconds).saturating_mul(1_000_000_000)));
        prop_assert_eq!(timers.due_modal(u64::MAX), Some(2));
    }
}
