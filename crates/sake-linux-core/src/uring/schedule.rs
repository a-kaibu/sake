//! 要求の指す時刻。

use super::timers::Instants;

/// 要求の時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    /// 今からの長さ。
    After(u64),
    /// 時計の指す時刻。
    At(u64),
}

impl Schedule {
    /// 時計の時刻かと、終わる時刻。
    ///
    /// # 契約
    /// - 後: 長さは起きてからの時刻に足し、上限を超えない @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    #[must_use]
    pub const fn deadline(self, now: Instants) -> (bool, u64) {
        match self {
            Schedule::After(length) => (false, now.monotonic.saturating_add(length)),
            Schedule::At(time) => (true, time),
        }
    }
}
