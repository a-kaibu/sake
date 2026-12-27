//! 動画の時計。

use kome::{Duration, Instant};
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// MCI_MODE_STOP。
const MODE_STOP: u32 = 0x020D;
/// MCI_MODE_PLAY。
const MODE_PLAY: u32 = 0x020E;
/// MCI_MODE_PAUSE。
const MODE_PAUSE: u32 = 0x0211;

/// 再生の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Motion {
    /// 動画の時刻 `at` で止まっている。
    Stopped {
        /// 動画の時刻。
        at: Duration,
    },
    /// 動画の時刻 `at` で一時停止している。
    Paused {
        /// 動画の時刻。
        at: Duration,
    },
    /// 進んでいる。`anchor` の時刻に、動画の時刻が `base` だった。
    Playing {
        /// 進み始めた時刻。
        anchor: Instant,
        /// そのときの動画の時刻。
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
            Motion::Stopped { at } | Motion::Paused { at } => at,
            Motion::Playing { anchor, base } => Duration::from_nanos(base.nanos().saturating_add(now.nanos().saturating_sub(anchor.nanos()))),
        }
    }

    /// 時刻 `now` に一時停止した状態 (どの状態からでも一時停止になる、guest/mcipause.golden)。
    ///
    /// # 契約
    /// - 後: `now` の動画の時刻で一時停止 @test(pausing_keeps_the_position)
    #[must_use]
    pub const fn paused(self, now: Instant) -> Motion {
        Motion::Paused { at: self.position(now) }
    }

    /// 時刻 `now` に再開した状態。進んでいれば変わらない。
    ///
    /// # 契約
    /// - 後: 進んでいる状態で、`now` の動画の時刻は前と同じ @test(pausing_keeps_the_position)
    #[must_use]
    pub const fn resumed(self, now: Instant) -> Motion {
        match self {
            Motion::Playing { .. } => self,
            Motion::Stopped { at } | Motion::Paused { at } => Motion::Playing { anchor: now, base: at },
        }
    }

    /// MCI_STATUS_MODE の値。
    ///
    /// # 契約
    /// - 後: MCI_MODE_STOP・MCI_MODE_PLAY・MCI_MODE_PAUSE のうち状態の値 @test(modes_follow_the_state)
    #[must_use]
    pub const fn mode(self) -> u32 {
        match self {
            Motion::Stopped { .. } => MODE_STOP,
            Motion::Playing { .. } => MODE_PLAY,
            Motion::Paused { .. } => MODE_PAUSE,
        }
    }

    /// 時刻 `now` に再生を始めたばかりで、時刻が進んでいないか。
    ///
    /// # 契約
    /// - 後: 進んでいて、始まりが `now` 以後のときだけ真 @test(pausing_keeps_the_position)
    #[must_use]
    pub fn just_started(self, now: Instant) -> bool {
        matches!(self, Motion::Playing { anchor, .. } if anchor >= now)
    }

    /// MCI_PLAY が、待っている知らせをどうするか (guest/mcipause.golden)。
    ///
    /// # 契約
    /// - 後: 一時停止から MCI_FROM なしで続けるとき、知らせを求めれば置き換えた知らせ、求めなければそのまま。他は中断の知らせ @test(replaying_tells_what_happens_to_the_notice)
    #[must_use]
    pub const fn replaying(self, asked: Replay) -> Waiting {
        match self {
            Motion::Paused { .. } if !asked.from && asked.notify => Waiting::Superseded,
            Motion::Paused { .. } if !asked.from => Waiting::Kept,
            Motion::Paused { .. } | Motion::Stopped { .. } | Motion::Playing { .. } => Waiting::Aborted,
        }
    }
}

/// MCI_PLAY の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replay {
    /// MCI_FROM がある。
    pub from: bool,
    /// MCI_NOTIFY がある。
    pub notify: bool,
}

/// 待っている知らせの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// MCI_NOTIFY_ABORTED を届ける。
    Aborted,
    /// MCI_NOTIFY_SUPERSEDED を届ける。
    Superseded,
    /// 残す。
    Kept,
}
