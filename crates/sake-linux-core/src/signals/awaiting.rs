//! rt_sigtimedwait が待っている間のシグナル。

use crate::signal::Signal;
use super::{KERNEL_ONLY, Signals};

impl Signals {
    /// rt_sigtimedwait が `set` のシグナルを待ち始める。
    ///
    /// # 契約
    /// - 後: [`Signals::stop_awaiting`] まで、`set` のシグナルは配らず、呼び出しも中断しない。送るときの扱いは止めているシグナルのまま @test(sake-linux-core signals::tests::awaited_signals_are_left_to_the_wait)
    pub const fn await_set(&mut self, set: u64) {
        self.awaited = set & !KERNEL_ONLY;
    }

    /// 待っているシグナルの並び (待っていなければ空)。
    #[must_use]
    pub const fn awaited(&self) -> u64 {
        self.awaited
    }

    /// rt_sigtimedwait が待ち終える。
    ///
    /// # 契約
    /// - 後: 配るシグナルは、止めているものだけで決まる @test(sake-linux-core signals::tests::awaited_signals_are_left_to_the_wait)
    pub const fn stop_awaiting(&mut self) {
        self.awaited = 0;
    }

    /// 配らずに残すシグナルか: 止めているか、呼び出しが待っている。
    pub(super) const fn holds_back(&self, signal: Signal) -> bool {
        (self.blocked | self.awaited) & signal.bit() != 0
    }
}
