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
    #[save(1)]
    Idle,
    /// THREAD_PRIORITY_LOWEST。
    #[save(2)]
    Lowest,
    /// THREAD_PRIORITY_BELOW_NORMAL。
    #[save(3)]
    BelowNormal,
    /// THREAD_PRIORITY_NORMAL (作ったスレッドの優先度)。
    #[save(4)]
    Normal,
    /// THREAD_PRIORITY_ABOVE_NORMAL。
    #[save(5)]
    AboveNormal,
    /// THREAD_PRIORITY_HIGHEST。
    #[save(6)]
    Highest,
    /// "Audio" の仕事 (avrt) に入ったスレッドの優先度 13。SetThreadPriority では置けない。
    #[save(7)]
    AudioTask,
    /// THREAD_PRIORITY_TIME_CRITICAL。
    #[save(8)]
    TimeCritical,
}

impl Priority {
    /// 全ての優先度。
    pub const ALL: [Priority; 8] = [Priority::Idle, Priority::Lowest, Priority::BelowNormal, Priority::Normal, Priority::AboveNormal, Priority::Highest, Priority::AudioTask, Priority::TimeCritical];

    /// ゲストの語 `word` の優先度。
    ///
    /// # 契約
    /// - 拒む: THREAD_PRIORITY_* のどれでもない語なら `None` @kani(thread_priorities_round_trip) @test(thread_priority_words_round_trip)
    /// - 後: `word` を [`Priority::word`] に持つ優先度 @kani(thread_priorities_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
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
    ///
    /// 篩型で絞らない: 語は優先度ごとに決まる (値の対応は Kani が全ての優先度で示す)
    #[must_use]
    pub const fn word(self) -> u32 {
        let value: i32 = match self {
            Priority::Idle => -15,
            Priority::Lowest => -2,
            Priority::BelowNormal => -1,
            Priority::Normal => 0,
            Priority::AboveNormal => 1,
            Priority::Highest => 2,
            Priority::AudioTask => 13,
            Priority::TimeCritical => 15,
        };
        value.cast_unsigned()
    }
}
