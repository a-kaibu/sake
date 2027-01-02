//! `ptrace` の追い始め (PTRACE_ATTACH と PTRACE_SEIZE)。

use sake_linux_core::ptrace::{Options, Tracee};
use sake_linux_core::userns::places::Asker;
use sake_linux_core::userns::table::Users;

use crate::end::{Case, End, Signal};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::signals::{Cause, Queue, Sent};
use super::super::super::table::{Slot, Task, Held};
use super::super::super::{Processes, failure};

impl<M: Machine> Processes<M> {
    /// `task` の呼んだ PTRACE_ATTACH か、`seize` (番地と旗) のある PTRACE_SEIZE。ATTACH の相手は SIGSTOP で止まる。
    ///
    /// # 契約
    /// - 拒む: 無ければ ESRCH、SEIZE の番地が 0 でないか知らない旗は EIO、同じプロセス・受け取られていないプロセス・追われている相手・資格の無い相手は EPERM
    /// - 後: 相手は追う側のもの。ATTACH なら SIGSTOP が残る。グループの停止に居れば、先にその停止で止まる @test(ptrace_behaves_like_linux)
    pub(super) fn attach(&mut self, task: &Task<M::Cpu>, thread: u32, seize: Option<(u64, u64)>, users: &Users) -> Result<Result<u64, Case>, End> {
        let refused = |errno| Ok(Ok(failure(errno)));
        let pid = task.process.number();
        let outside = thread == self.outer.process || self.outsiders.iter().any(|holder| holder.process == thread);
        let own = thread == pid || thread == task.thread || self.tasks.sibling(pid, thread).is_some();
        if !own && !outside && !matches!(self.tasks.get(thread), Some(Slot::Zombie(_))) && self.tasks.thread(thread).is_none() {
            return refused(Errno::NoProcess);
        }
        let options = match seize {
            None => None,
            Some((address, data)) => {
                if address != 0 {
                    return refused(Errno::Io);
                }
                let Ok(options) = Options::parsed(data) else { return refused(Errno::Io) };
                if options.suspends_seccomp && !Self::may_suspend(task, users) {
                    return refused(Errno::NotPermitted);
                }
                Some(options)
            }
        };
        let mine = task.own.credentials();
        // (実行の外のプロセスは追えない)
        if outside {
            return if mine.user.number() == 0 { Ok(Err(Case::OtherProcess)) } else { refused(Errno::NotPermitted) };
        }
        let Some(Held { state: held, entry }) = (if own { None } else { self.tasks.thread_mut(thread) }) else { return refused(Errno::NotPermitted) };
        let reach = users.reach(Asker { process: pid, user: mine.user }, held.number());
        if entry.strand.own.trace.is_some() || !mine.may_attach(entry.strand.own.credentials(), reach) {
            return refused(Errno::NotPermitted);
        }
        entry.strand.signals.trace(true);
        // (ATTACH は SIGSTOP で止める。SEIZE は止めない)
        if options.is_none() {
            match entry.strand.signals.post(&mut held.handlers, Signal::STOP, Cause::Kernel, Queue::Thread) {
                Sent::Ends | Sent::Passed | Sent::Full => {}
            }
        }
        entry.strand.own.trace = Some(if let Some(options) = options { Tracee::seize(pid, options) } else { Tracee::new(pid) });
        if let Some(signal) = held.job.halted() {
            entry.strand.signals.join_stop(signal);
        }
        Ok(Ok(0))
    }
}
