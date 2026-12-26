//! プロセスの実時間のタイマー (`ITIMER_REAL`。`alarm` と `setitimer`)。
//!
//! 時刻は起動からのナノ秒で、呼ぶ側が時計を読んで渡す。

use crate::time::SECOND;

/// 次に鳴るまでと、その後の間隔 (ナノ秒)。掛かっていなければ `value` は 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setting {
    /// 次に鳴るまで。
    pub value: u64,
    /// 鳴った後の間隔。0 なら一度だけ。
    pub every: u64,
}

/// プロセスの実時間のタイマー。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    /// 次に鳴る時刻。
    at: Option<u64>,
    /// 鳴った後の間隔。
    every: u64,
}

impl Timer {
    /// 掛かっていないタイマー。
    pub const OFF: Timer = Timer { at: None, every: 0 };

    /// 次に鳴る時刻。
    #[must_use]
    pub const fn deadline(self) -> Option<u64> {
        self.at
    }

    /// 今の残り (`getitimer`)。過ぎていてまだ鳴らしていなければ、1 マイクロ秒。
    ///
    /// # 契約
    /// - 後: 掛かっていれば残りは 0 でない @test(sake-linux-core timer::tests::a_timer_counts_down_and_rings)
    ///
    /// 篩型で絞らない: 時刻はどの値でも
    #[must_use]
    pub fn get(self, now: u64) -> Setting {
        match self.at {
            None => Setting { value: 0, every: self.every },
            Some(at) => Setting { value: at.saturating_sub(now).max(1_000), every: self.every },
        }
    }

    /// 掛け直して、前の残りを返す (`setitimer`)。`value` が 0 なら止める。
    ///
    /// # 契約
    /// - 後: 返すのは直前の [`Timer::get`] @test(sake-linux-core timer::tests::a_timer_counts_down_and_rings)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの長さでも
    pub fn set(&mut self, now: u64, Setting { value, every }: Setting) -> Setting {
        let before = self.get(now);
        *self = if value == 0 { Timer::OFF } else { Timer { at: Some(now.saturating_add(value)), every } };
        before
    }

    /// `seconds` 秒の後に一度鳴らす (`alarm`)。返すのは前の残りの秒で、半分以上は切り上げ、1 秒未満は 1。
    ///
    /// # 契約
    /// - 後: 掛かっていなければ 0 @test(sake-linux-core timer::tests::alarm_answers_in_whole_seconds)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの秒数でも
    pub fn alarm(&mut self, now: u64, seconds: u32) -> u64 {
        let before = self.set(now, Setting { value: u64::from(seconds).saturating_mul(SECOND), every: 0 });
        let (whole, rest) = (before.value / SECOND, before.value % SECOND);
        if (whole == 0 && rest > 0) || rest >= SECOND / 2 { whole.saturating_add(1) } else { whole }
    }

    /// 時刻が来ていれば鳴らす。間隔があれば、`now` より後の次の区切りに掛け直す。
    ///
    /// # 契約
    /// - 後: 鳴ったかどうか。鳴った後は、次の時刻が `now` より後か、止まっている @test(sake-linux-core timer::tests::a_timer_counts_down_and_rings)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも
    pub fn ring(&mut self, now: u64) -> bool {
        let Some(at) = self.at.filter(|at| *at <= now) else { return false };
        self.at = now.saturating_sub(at).checked_rem(self.every).map(|past| now.saturating_add(self.every.saturating_sub(past)));
        true
    }
}

#[cfg(test)]
mod tests;
