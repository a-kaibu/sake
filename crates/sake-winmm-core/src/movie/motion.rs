//! 動画の時計。

use kome::{Duration, Instant};
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 再生の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Motion {
    /// 動画の時刻 `at` で止まっている。
    #[save(1)]
    Stopped {
        /// 動画の時刻。
        #[save(1)]
        at: Duration,
    },
    /// 進んでいる。`anchor` の時刻に、動画の時刻が `base` だった。
    #[save(2)]
    Playing {
        /// 進み始めた時刻。
        #[save(1)]
        anchor: Instant,
        /// そのときの動画の時刻。
        #[save(2)]
        base: Duration,
    },
}

impl Motion {
    /// 時刻 `now` の動画の時刻。
    ///
    /// # 契約
    /// - 後: 進んでいれば、進み始めた時刻からの経過を足した時刻 @test(a_motion_follows_the_clock) @kani(winmm_movie_motion)
    #[must_use]
    pub const fn position(self, now: Instant) -> Duration {
        match self {
            Motion::Stopped { at } => at,
            Motion::Playing { anchor, base } => Duration::from_nanos(base.nanos().saturating_add(now.nanos().saturating_sub(anchor.nanos()))),
        }
    }
}
