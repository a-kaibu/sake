//! 知らせのイベントを立てる時刻: 装置の 10 ミリ秒の格子の境ごと。
//!
//! 鳴らし始めるまでは知らせず、止めた後は 40 回の境まで知らせ続ける (guest/wasapiflags.golden)。

use kome::Instant;
use sake_save::Save;

/// 格子の間隔 (ナノ秒)。
const PERIOD_NANOS: u64 = 10_000_000;
/// 止めた後に知らせ続ける境の数。
const TAIL: u64 = 40;

/// 知らせの進み具合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Beat {
    /// 知らせない。
    #[default]
    #[save(1)]
    Still,
    /// 鳴っている。`seen` は知らせ終えた格子の境の数。
    #[save(2)]
    Running {
        /// 境の数。
        #[save(1)]
        seen: u64,
    },
    /// 止めた後、あと `left` 回の境まで知らせる。
    #[save(3)]
    Trailing {
        /// 境の数。
        #[save(1)]
        seen: u64,
        /// 残りの回数。
        #[save(2)]
        left: u64,
    },
}

/// 時刻 `now` までの格子の境の数。
const fn grid(now: Instant) -> u64 {
    now.nanos().wrapping_div(PERIOD_NANOS)
}

impl Beat {
    /// 時刻 `now` に鳴らし始めた。
    ///
    /// # 契約
    /// - 後: 次の境から知らせる @test(a_beat_runs_on_the_grid_and_trails_after_a_stop)
    pub const fn start(&mut self, now: Instant) {
        *self = Beat::Running { seen: grid(now) };
    }

    /// 時刻 `now` に止めた。
    ///
    /// # 契約
    /// - 後: 鳴っていたなら、あと 40 回の境まで知らせる @test(a_beat_runs_on_the_grid_and_trails_after_a_stop)
    pub const fn stop(&mut self, now: Instant) {
        if let Beat::Running { .. } = self {
            *self = Beat::Trailing { seen: grid(now), left: TAIL };
        }
    }

    /// 時刻 `now` に知らせるか。
    ///
    /// # 契約
    /// - 後: 前に答えた後で境を過ぎていれば真で、過ぎた境は数え終える。止めた後の 40 回を過ぎれば知らせない @test(a_beat_runs_on_the_grid_and_trails_after_a_stop)
    pub const fn due(&mut self, now: Instant) -> bool {
        let line = grid(now);
        match *self {
            Beat::Running { seen } if line > seen => {
                *self = Beat::Running { seen: line };
                true
            }
            Beat::Trailing { seen, left } if line > seen => {
                let left = left.saturating_sub(line.saturating_sub(seen));
                *self = if left == 0 { Beat::Still } else { Beat::Trailing { seen: line, left } };
                true
            }
            Beat::Still | Beat::Running { .. } | Beat::Trailing { .. } => false,
        }
    }

    /// 次に知らせる時刻。
    ///
    /// # 契約
    /// - 後: 知らせないなら `None`、他は数え終えた次の境 @test(a_beat_runs_on_the_grid_and_trails_after_a_stop)
    #[must_use]
    pub const fn next(&self) -> Option<Instant> {
        match *self {
            Beat::Still => None,
            Beat::Running { seen } | Beat::Trailing { seen, .. } => Some(Instant::from_nanos(seen.saturating_add(1).saturating_mul(PERIOD_NANOS))),
        }
    }
}

#[cfg(test)]
mod tests;
