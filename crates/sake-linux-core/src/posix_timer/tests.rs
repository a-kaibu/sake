use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn a_timer_counts_and_rearms_on_delivery(start in 0..1_000_000_u64, value in 1..1_000_000_u64, every in prop_oneof![Just(0_u64), 1..10_000_u64], late in 0..3_000_000_u64, thread in any::<u32>()) {
        let mut timers = Timers::default();
        let notify = Notify::Signal { signal: Signal::ALARM, value: 7, thread: None };
        prop_assert_eq!(timers.upcoming(), 0);
        let id = timers.create(Measured::Steady, notify);
        prop_assert_eq!(id, 0);
        prop_assert_eq!(timers.set(id, start, Setting { value, every }), Some(Setting::default()));
        prop_assert_eq!(timers.get(id, start), Some(Setting { value, every }));
        prop_assert_eq!(timers.deadline(), Some(start.saturating_add(value)));
        prop_assert!(timers.ring(start.saturating_add(value).saturating_sub(1), thread).is_empty());

        let now = start.saturating_add(value).saturating_add(late);
        let fired = timers.ring(now, thread);
        prop_assert_eq!(fired.len(), 1);
        let stamp = fired[0].stamp;
        prop_assert!(timers.current(stamp));
        prop_assert_eq!(timers.deadline(), None);
        let left = timers.get(id, now).map(|setting| setting.value);
        if every == 0 {
            prop_assert_eq!(left, Some(0));
        } else {
            prop_assert!(left.is_some_and(|left| left > 0 && left <= every));
        }

        let overrun = timers.deliver(stamp, now);
        prop_assert_eq!(overrun.map(u64::from), Some(late.checked_div(every).unwrap_or(0)));
        prop_assert_eq!(timers.overrun(id), overrun);
        prop_assert!(!timers.current(stamp));
        prop_assert!(timers.deadline().is_none_or(|next| next > now));
        prop_assert_eq!(timers.deliver(stamp, now), None);
    }

    #[test]
    fn setting_again_or_deleting_drops_the_waiting_signal(value in 1..1_000_u64, again in 0..1_000_u64, target in any::<u32>()) {
        let mut timers = Timers::default();
        let id = timers.create(Measured::Wall, Notify::Signal { signal: Signal::ALARM, value: 0, thread: Some(target) });
        prop_assert_eq!(timers.measured(id), Some(Measured::Wall));
        timers.set(id, 0, Setting { value, every: 0 });
        prop_assert!(timers.ring(value, target.wrapping_add(1)).is_empty());
        let stamp = timers.ring(value, target)[0].stamp;
        timers.set(id, value, Setting { value: again, every: 0 });
        prop_assert!(!timers.current(stamp));
        prop_assert!(timers.delete(id));
        prop_assert!(!timers.delete(id));
        prop_assert_eq!(timers.get(id, value), None);
    }

    #[test]
    fn executing_drops_only_the_created_timers(value in 1..1_000_u64, interval in 1..1_000_u64) {
        let mut alarms = Alarms::default();
        alarms.interval.set(0, Setting { value: interval, every: 0 });
        let id = alarms.posix.create(Measured::Steady, Notify::Signal { signal: Signal::ALARM, value: 0, thread: None });
        alarms.posix.set(id, 0, Setting { value, every: 0 });
        prop_assert_eq!(alarms.deadline(), Some(value.min(interval)));
        alarms.execute();
        prop_assert_eq!(alarms.deadline(), Some(interval));
        prop_assert_eq!(alarms.posix.upcoming(), 0);
    }

    #[test]
    fn a_time_already_passed_rings_at_once(now in 1_000_000..2_000_000_u64, late in 1..1_000_000_u64, thread in any::<u32>()) {
        let mut timers = Timers::default();
        let id = timers.create(Measured::Wall, Notify::Signal { signal: Signal::ALARM, value: 0, thread: None });
        timers.set(id, now, Setting { value: 1, every: 0 });
        timers.overdue(id, late);
        prop_assert_eq!(timers.ring(now, thread).len(), 1);
    }

    #[test]
    fn an_ignored_signal_ends_a_single_timer(value in 1..1_000_u64, every in prop_oneof![Just(0_u64), 1..1_000_u64], thread in any::<u32>()) {
        let mut timers = Timers::default();
        let id = timers.create(Measured::Steady, Notify::Signal { signal: Signal::ALARM, value: 0, thread: None });
        timers.set(id, 0, Setting { value, every });
        prop_assert_eq!(timers.ring(value, thread).len(), 1);
        timers.ignored(id);
        prop_assert_eq!(timers.ring(value, thread).len(), usize::from(every != 0));
    }
}
