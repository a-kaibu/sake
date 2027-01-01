//! `ptrace` の追い始め (PTRACE_ATTACH)。

use sake_linux_core::ptrace::Tracee;
use sake_linux_core::userns::places::Asker;
use sake_linux_core::userns::table::Users;

use crate::end::{Case, End, Signal};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::signals::{Cause, Queue, Sent};
use super::super::super::table::{Slot, Task, Held};
use super::super::super::{Processes, failure};

impl<M: Machine> Processes<M> {
    /// `task` の呼んだ PTRACE_ATTACH。相手は SIGSTOP で止まる。
    ///
    /// # 契約
    /// - 拒む: 無ければ ESRCH、同じプロセス・受け取られていないプロセス・追われている相手・資格の無い相手は EPERM
    /// - 後: 相手は追う側のもので、SIGSTOP が残る。グループの停止に居れば、先にその停止で止まる @test(ptrace_behaves_like_linux)
    pub(super) fn attach(&mut self, task: &Task<M::Cpu>, thread: u32, users: &Users) -> Result<Result<u64, Case>, End> {
        let refused = |errno| Ok(Ok(failure(errno)));
        let pid = task.process.number();
        if thread == pid || thread == task.thread || self.tasks.sibling(pid, thread).is_some() {
            return refused(Errno::NotPermitted);
        }
        let mine = task.own.credentials();
        // (実行の外のプロセスは追えない)
        if thread == self.outer.process || self.outsiders.iter().any(|holder| holder.process == thread) {
            return if mine.user.number() == 0 { Ok(Err(Case::OtherProcess)) } else { refused(Errno::NotPermitted) };
        }
        if matches!(self.tasks.get(thread), Some(Slot::Zombie(_))) {
            return refused(Errno::NotPermitted);
        }
        let Some(Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return refused(Errno::NoProcess) };
        let reach = users.reach(Asker { process: pid, user: mine.user }, held.number());
        if entry.strand.own.trace.is_some() || !mine.may_attach(entry.strand.own.credentials(), reach) {
            return refused(Errno::NotPermitted);
        }
        entry.strand.own.trace = Some(Tracee::new(pid));
        entry.strand.signals.trace(true);
        match entry.strand.signals.post(&mut held.handlers, Signal::STOP, Cause::Kernel, Queue::Thread) {
            Sent::Ends | Sent::Passed | Sent::Full => {}
        }
        if let Some(signal) = held.job.halted() {
            entry.strand.signals.join_stop(signal);
        }
        Ok(Ok(0))
    }
}
