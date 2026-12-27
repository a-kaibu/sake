use super::*;

proptest::proptest! {
    #[test]
    fn a_due_time_follows_now(now: u64, span: u64) {
        let got = due_after(Instant::from_nanos(now), Duration::from_nanos(span)).map(Instant::nanos);
        proptest::prop_assert_eq!(got, now.checked_add(span));
    }

    #[test]
    fn a_timer_number_follows_the_last_one(last: u32) {
        proptest::prop_assert_eq!(next_number(last).map(u64::from), (last < u32::MAX).then(|| u64::from(last) + 1));
    }

    #[test]
    fn a_delay_in_range_is_that_many_milliseconds(delay: u32) {
        let in_range = (PERIOD_MIN..=PERIOD_MAX).contains(&delay);
        let got = span(delay).map(Duration::nanos);
        proptest::prop_assert_eq!(got, in_range.then(|| u64::from(delay) * 1_000_000));
    }

    #[test]
    fn a_periodic_timer_advances_by_its_period(due: u64, period: Option<u64>) {
        let event = Event { due: Instant::from_nanos(due), period: period.map(Duration::from_nanos), callback: 1, user: 2 };
        let got = event.fired().map(|fired| match fired {
            Fired::Again(next) => Some(next.due.nanos()),
            Fired::Once => None,
        });
        let want = match period {
            Some(period) => due.checked_add(period).map(Some),
            None => Some(None),
        };
        proptest::prop_assert_eq!(got, want);
    }
}
