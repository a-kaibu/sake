//! POSIX のタイマーの残したシグナルを探すことと、捨てること。

use super::{Cause, ProcessSignals, Signals, Waiting};
use crate::posix_timer::Stamp;

/// タイマーのシグナルなら、番号と掛け直しの番号。
const fn timer(waiting: &Waiting) -> Option<Stamp> {
    match waiting.cause {
        Cause::Timer { stamp, .. } => Some(stamp),
        Cause::Sent { .. } | Cause::Directed { .. } | Cause::Kernel | Cause::Trapped { .. } | Cause::Child { .. } | Cause::Fault { .. } | Cause::Syscall { .. } | Cause::Rewritten { .. } | Cause::Ready { .. } => None,
    }
}

impl Signals {
    /// タイマー `id` のシグナルが残っているか。
    #[must_use]
    pub fn holds_timer(&self, process: &ProcessSignals, id: u32) -> bool {
        self.pending.iter().chain(&process.pending).any(|waiting| timer(waiting).is_some_and(|held| held.id == id))
    }

    /// `current` が偽を返すタイマーのシグナルを捨てる。
    pub fn retain_timers(&mut self, process: &mut ProcessSignals, current: impl Fn(Stamp) -> bool) {
        let kept = |waiting: &Waiting| timer(waiting).is_none_or(&current);
        self.pending.retain(kept);
        process.pending.retain(kept);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::signal::Signal;
    use crate::signals::Queue;

    proptest! {
        #[test]
        fn stale_timer_signals_are_dropped_and_others_stay(id in 0..8_u32, sequence in any::<u32>(), thread in any::<bool>()) {
            let (mut signals, mut process) = (Signals::default(), ProcessSignals::default());
            let queue = if thread { Queue::Thread } else { Queue::Process };
            let cause = Cause::Timer { stamp: Stamp { id, sequence }, value: 0, overrun: 0 };
            signals.post(&mut process, Signal::ALARM, cause, queue);
            signals.post(&mut process, Signal::HANG_UP, Cause::Kernel, queue);
            prop_assert!(signals.holds_timer(&process, id));
            prop_assert!(!signals.holds_timer(&process, id.wrapping_add(1)));
            signals.retain_timers(&mut process, |_| true);
            prop_assert!(signals.holds_timer(&process, id));
            signals.retain_timers(&mut process, |held| held.sequence != sequence);
            prop_assert!(!signals.holds_timer(&process, id));
            prop_assert!(signals.any_pending(&process));
        }
    }
}
