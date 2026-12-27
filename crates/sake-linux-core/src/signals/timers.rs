//! POSIX のタイマーの残したシグナルを探すことと、捨てること。

use super::{Cause, ProcessSignals, Signals, Waiting};

/// タイマーのシグナルなら、番号と掛け直しの番号。
const fn timer(waiting: &Waiting) -> Option<(u32, u32)> {
    match waiting.cause {
        Cause::Timer { id, sequence, .. } => Some((id, sequence)),
        Cause::Sent { .. } | Cause::Directed { .. } | Cause::Kernel | Cause::Child { .. } | Cause::Fault { .. } => None,
    }
}

impl Signals {
    /// タイマー `id` のシグナルが残っているか。
    #[must_use]
    pub fn holds_timer(&self, process: &ProcessSignals, id: u32) -> bool {
        self.pending.iter().chain(&process.pending).any(|waiting| timer(waiting).is_some_and(|(held, _)| held == id))
    }

    /// `current` が偽を返すタイマーのシグナルを捨てる。
    pub fn retain_timers(&mut self, process: &mut ProcessSignals, current: impl Fn(u32, u32) -> bool) {
        let kept = |waiting: &Waiting| timer(waiting).is_none_or(|(id, sequence)| current(id, sequence));
        self.pending.retain(kept);
        process.pending.retain(kept);
    }
}
