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
