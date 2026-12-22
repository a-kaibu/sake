//! ウィンドウかスレッドのタイマ。

use core::num::NonZeroU64;

use kome::{Instant, ThreadId};

/// タイマ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// 持ち主のスレッド。
    pub thread: ThreadId,
    /// ウィンドウ (0 ならスレッドのタイマ)。
    pub hwnd: u32,
    /// 番号。
    pub id: u32,
    /// 周期 (ナノ秒)。
    pub period: NonZeroU64,
    /// 次の期限。
    pub due: Instant,
    /// TIMERPROC (0 なら無し)。
    pub proc_addr: u32,
    /// 作った順。同じ時計の割り込みで出せる状態になったタイマは後に作ったものから出る (置き直しても変わらない。
    /// Windows 実機の guest/timerorder.golden)。
    pub order: u64,
}

impl Timer {
    /// 期限を、`now` より後になるまで周期の倍数だけ進める。
    ///
    /// # 契約
    /// - 後: 期限を周期の倍数だけ進め、`now` より後の最も近い期限にする (何周期過ぎても一つだけ) @test(taking_follows_the_windows_order)
    /// - 変える: self.due
    pub fn restart(&mut self, now: Instant) {
        let late = now.nanos().saturating_sub(self.due.nanos());
        let periods = (late / self.period).saturating_add(1);
        self.due = Instant::from_nanos(self.due.nanos().saturating_add(periods.saturating_mul(self.period.get())));
    }
}
