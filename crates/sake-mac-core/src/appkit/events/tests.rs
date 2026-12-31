use proptest::prelude::*;

use super::{Empty, Idle, Phase, Polling, REST, since};

proptest! {
    #[test]
    fn a_mask_names_types_by_bit(mask: u64) {
        prop_assert_eq!(Phase::Down.within(mask), mask >> Phase::Down.number() & 1 == 1);
        prop_assert_eq!(Phase::Up.within(mask), mask >> Phase::Up.number() & 1 == 1);
    }

    #[test]
    fn a_date_is_so_long_after_now(now in 0_u64..1 << 62, millis in -1_000_000_i32..1_000_000) {
        let seconds = f64::from(millis) / 1000.0;
        let at = since(now, seconds).unwrap();
        let span = u64::from(millis.unsigned_abs()).saturating_mul(1_000_000);
        let expected = if millis < 0 { now.saturating_sub(span) } else { now.saturating_add(span) };
        prop_assert!(at.abs_diff(expected) <= 1);
        prop_assert_eq!(since(now, f64::NAN), None);
        prop_assert_eq!(since(now, f64::INFINITY), Some(u64::MAX));
        prop_assert_eq!(since(now, f64::NEG_INFINITY), Some(0));
    }

    #[test]
    fn a_waiting_call_waits_until_its_date(now: u64, later in 1_u64..1000, interactive: bool) {
        prop_assume!(now.checked_add(later).is_some());
        let until = now.saturating_add(later);
        prop_assert_eq!(Polling::default().nothing(Empty { now, until, interactive }), Idle::Wait(until));
    }

    #[test]
    fn a_repeated_poll_rests_once(start in 0_u64..1 << 62, interactive: bool) {
        let mut polling = Polling::default();
        let poll = |polling: &mut Polling, now| polling.nothing(Empty { now, until: 0, interactive });
        prop_assert_eq!(poll(&mut polling, start), Idle::Nil);
        let second = poll(&mut polling, start);
        if interactive {
            let end = start.saturating_add(REST);
            prop_assert_eq!(second, Idle::Wait(end));
            prop_assert_eq!(polling.resting(), Some(end));
            prop_assert_eq!(poll(&mut polling, start.saturating_add(REST - 1)), Idle::Wait(end));
            prop_assert_eq!(poll(&mut polling, end), Idle::Nil);
        } else {
            prop_assert_eq!(second, Idle::Nil);
        }
        polling.delivered();
        prop_assert_eq!(poll(&mut polling, start), Idle::Nil);
    }
}
