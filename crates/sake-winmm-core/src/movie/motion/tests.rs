use super::*;

/// 止まっていれば時刻は動かず、進んでいれば、進み始めた時刻からの経過だけ進む (進み始める前の時刻では動かない)。
#[test]
fn a_motion_follows_the_clock() {
    let base = Duration::from_nanos(7);
    let anchor = Instant::from_nanos(100);
    let playing = Motion::Playing { anchor, base };
    let at = |motion: Motion, now| motion.position(Instant::from_nanos(now)).nanos();
    assert_eq!((at(Motion::Stopped { at: base }, 500), at(playing, 99), at(playing, 100), at(playing, 130)), (7, 7, 7, 37));
}

#[test]
fn modes_follow_the_state() {
    let at = Duration::from_nanos(5);
    assert_eq!(Motion::Stopped { at }.mode(), 0x020D);
    assert_eq!(Motion::Paused { at }.mode(), 0x0211);
    assert_eq!(Motion::Playing { anchor: Instant::from_nanos(0), base: at }.mode(), 0x020E);
}

#[test]
fn replaying_tells_what_happens_to_the_notice() {
    let at = Duration::from_nanos(5);
    let paused = Motion::Paused { at };
    assert_eq!(paused.replaying(Replay { from: false, notify: true }), Waiting::Superseded);
    assert_eq!(paused.replaying(Replay { from: false, notify: false }), Waiting::Kept);
    assert_eq!(paused.replaying(Replay { from: true, notify: false }), Waiting::Aborted);
    assert_eq!(Motion::Playing { anchor: Instant::from_nanos(0), base: at }.replaying(Replay { from: false, notify: true }), Waiting::Aborted);
}

proptest::proptest! {
    /// 一時停止は位置を止め、再開は同じ位置から進む。
    #[test]
    fn pausing_keeps_the_position(anchor: u32, base: u32, paused in 0_u64..1 << 40, resumed in 0_u64..1 << 40, from: bool, notify: bool) {
        let playing = Motion::Playing { anchor: Instant::from_nanos(u64::from(anchor)), base: Duration::from_nanos(u64::from(base)) };
        let at = |nanos| Instant::from_nanos(nanos);
        let stopped = playing.paused(at(paused));
        proptest::prop_assert_eq!(stopped.position(at(resumed)), playing.position(at(paused)));
        proptest::prop_assert!(!stopped.just_started(at(resumed)));
        proptest::prop_assert_eq!(stopped.replaying(Replay { from, notify }) == Waiting::Aborted, from);
        let again = stopped.resumed(at(resumed));
        proptest::prop_assert_eq!(again.position(at(resumed)), stopped.position(at(resumed)));
        proptest::prop_assert_eq!(again.resumed(at(resumed)), again);
        proptest::prop_assert!(again.just_started(at(resumed)));
    }
}
