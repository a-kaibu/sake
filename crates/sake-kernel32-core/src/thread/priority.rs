//! スレッドの優先度の語。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// スレッドの優先度 (THREAD_PRIORITY_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Priority {
    /// THREAD_PRIORITY_IDLE。
    Idle,
    /// THREAD_PRIORITY_LOWEST。
    Lowest,
    /// THREAD_PRIORITY_BELOW_NORMAL。
    BelowNormal,
    /// THREAD_PRIORITY_NORMAL (作ったスレッドの優先度)。
    Normal,
    /// THREAD_PRIORITY_ABOVE_NORMAL。
    AboveNormal,
    /// THREAD_PRIORITY_HIGHEST。
    Highest,
    /// 仕事 (avrt) に入ったスレッドの優先度 11 ("Games")。ここから [`Priority::Mmcss18`] までは SetThreadPriority では置けない。
    Mmcss11,
    /// 仕事に入ったスレッドの優先度 12 ("Playback")。
    Mmcss12,
    /// 仕事に入ったスレッドの優先度 13 ("Audio"・"Distribution")。
    Mmcss13,
    /// 仕事に入ったスレッドの優先度 14 ("Capture"・"Window Manager")。
    Mmcss14,
    /// THREAD_PRIORITY_TIME_CRITICAL。
    TimeCritical,
    /// 仕事に入ったスレッドの優先度 18 ("DisplayPostProcessing")。
    Mmcss18,
}

impl Priority {
    /// 全ての優先度。
    pub const ALL: [Priority; 12] = [Priority::Idle, Priority::Lowest, Priority::BelowNormal, Priority::Normal, Priority::AboveNormal, Priority::Highest, Priority::Mmcss11, Priority::Mmcss12, Priority::Mmcss13, Priority::Mmcss14, Priority::TimeCritical, Priority::Mmcss18];

    /// ゲストの語 `word` の優先度。
    ///
    /// # 契約
    /// - 拒む: THREAD_PRIORITY_* のどれでもない語なら `None` @kani(thread_priorities_round_trip) @test(thread_priority_words_round_trip)
    /// - 後: `word` を [`Priority::word`] に持つ優先度 @kani(thread_priorities_round_trip)
    #[must_use]
    pub const fn of(word: u32) -> Option<Priority> {
        match word.cast_signed() {
            -15 => Some(Priority::Idle),
            -2 => Some(Priority::Lowest),
            -1 => Some(Priority::BelowNormal),
            0 => Some(Priority::Normal),
            1 => Some(Priority::AboveNormal),
            2 => Some(Priority::Highest),
            15 => Some(Priority::TimeCritical),
            _ => None,
        }
    }

    /// ゲストへ返す語。
    ///
    /// # 契約
    /// - 後: THREAD_PRIORITY_* の値を符号つきの 32 ビットで表した語 @kani(thread_priorities_round_trip)
    #[must_use]
    pub const fn word(self) -> u32 {
        let value: i32 = match self {
            Priority::Idle => -15,
            Priority::Lowest => -2,
            Priority::BelowNormal => -1,
            Priority::Normal => 0,
            Priority::AboveNormal => 1,
            Priority::Highest => 2,
            Priority::Mmcss11 => 11,
            Priority::Mmcss12 => 12,
            Priority::Mmcss13 => 13,
            Priority::Mmcss14 => 14,
            Priority::Mmcss18 => 18,
            Priority::TimeCritical => 15,
        };
        value.cast_unsigned()
    }
}
