use super::*;

fn at(millis: u64) -> Instant {
    Instant::from_nanos(millis.saturating_mul(1_000_000))
}

#[test]
fn a_far_timer_is_settled_and_a_near_one_is_waited_for() {
    let idle = |until| Pause::Idle { until, host: Requests::Settled };
    assert_eq!(rest(idle(None), at(10), 0, at(0)), Rest::Settled);
    assert_eq!(rest(idle(Some(at(540))), at(10), 0, at(0)), Rest::Settled);
    assert_eq!(rest(idle(Some(at(26))), at(10), 0, at(0)), Rest::Sleep(at(26)));
    assert_eq!(rest(idle(Some(at(5_000))), at(10), 1, at(0)), Rest::Sleep(at(5_000)));
    assert_eq!(rest(idle(Some(at(10_020))), at(10_001), 0, at(0)), Rest::Busy);
    assert_eq!(rest(Pause::Budget, at(10), 0, at(0)), Rest::Run);
}
