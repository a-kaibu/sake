//! 追われているスレッドを引く。

use sake_linux_core::ptrace::Tracee;
use super::{Held, Process, Slot, Table, Waited};

impl<C> Process<C> {
    /// プロセス `tracer` が追っている、長のスレッドの追われ方。
    pub(super) fn tracee(&self, tracer: u32) -> Option<Tracee> {
        self.threads.get(&self.state.number())?.strand.own.trace.filter(|tracee| tracee.tracer() == tracer)
    }
}

impl<C> Slot<C> {
    /// プロセス `tracer` が追っているか。
    pub(super) fn traced_by(&self, tracer: u32) -> bool {
        match self {
            Slot::Live(process) => process.tracee(tracer).is_some(),
            Slot::Lent(_) | Slot::Zombie(_) => false,
        }
    }
}

impl<C> Table<C> {
    /// スレッド `thread` をプロセス `tracer` が追っていれば、その追われ方。
    pub(in crate::run) fn tracee_of(&self, thread: u32, tracer: u32) -> Option<Tracee> {
        let (_, entry) = self.thread(thread)?;
        entry.strand.own.trace.filter(|tracee| tracee.tracer() == tracer)
    }

    /// プロセス `tracer` が追っているスレッドの番号。
    pub(in crate::run) fn tracees(&self, tracer: u32) -> Vec<u32> {
        let mut tracees = Vec::new();
        for slot in self.0.values() {
            for (thread, entry) in slot.entries().into_iter().flatten() {
                if entry.strand.own.trace.is_some_and(|tracee| tracee.tracer() == tracer) {
                    tracees.push(*thread);
                }
            }
        }
        tracees
    }

    /// 追われて止まったプロセス `pid` の、まだ知らせていない停止。`kept` でなければ知らせたことにする。
    ///
    /// # 契約
    /// - 後: 停止は一度だけ知らせる @test(ptrace_behaves_like_linux)
    pub(super) fn traced_stop(&mut self, pid: u32, kept: bool) -> Option<Waited> {
        let Held { state, entry } = self.thread_mut(pid)?;
        let tracee = entry.strand.own.trace.as_mut()?;
        let stop = tracee.unreported()?;
        let marked = tracee.options().marks_calls;
        if !kept {
            tracee.reported();
        }
        let user = state.identity(&entry.strand.own).user;
        Some(Waited { word: stop.word(marked), child: stop.waited(marked), user, usage: state.account.whole() })
    }
}
