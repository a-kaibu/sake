//! 動画の時計の証明。

use super::Motion;
use kome::{Duration, Instant};

/// 止まっていれば時計に依らず、進んでいれば、進み始めた時刻からの経過だけ進み、時計が進めば戻らない。任意の時刻。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_movie_motion() {
    let (base, anchor, now, later): (u64, u64, u64, u64) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(now <= later);
    let at = |motion: Motion, time: u64| motion.position(Instant::from_nanos(time)).nanos();
    let stopped = Motion::Stopped { at: Duration::from_nanos(base) };
    assert_eq!(at(stopped, now), base);
    let playing = Motion::Playing { anchor: Instant::from_nanos(anchor), base: Duration::from_nanos(base) };
    assert!(at(playing, now) <= at(playing, later));
    if now <= anchor {
        assert_eq!(at(playing, now), base);
    } else if let Some(sum) = base.checked_add(now - anchor) {
        assert_eq!(at(playing, now), sum);
    } else {
        assert_eq!(at(playing, now), u64::MAX);
    }
}
