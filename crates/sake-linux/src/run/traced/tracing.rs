//! 追う側と追われるスレッドの間の、止まる・放す・終わるの受け渡し。

use sake_linux_core::pidns::Shown;
use sake_linux_core::userns::Global;
use sake_linux_core::ptrace::{Onward, Stop};

use crate::end::{End, Signal};
use crate::machine::Machine;
use crate::signals::{Cause, Queue, Sent, ProcessSignals, Signals};
use crate::thread::Thread;
use crate::end::state;
use super::super::table::{self, Mourned, Run, Task, Waited};
use super::super::{Processes, exit, hear};
use super::release;

impl<M: Machine> Processes<M> {
    /// 表から外れているスレッド `task` を追う側を待って止め、追う側に SIGCHLD で知らせる。グループの停止なら、プロセスも止める。
    pub(in crate::run) fn trace_halt(&mut self, mut task: Task<M::Cpu>, stop: Stop) {
        let (thread, user, pid) = (task.thread, task.own.user(), task.process.number());
        let ticks = sake_cpu::alu::low32(task.process.account.own.ticks());
        let Some(tracee) = task.own.trace else {
            self.tasks.put(task, Run::Traced);
            return;
        };
        let parent = task.process.member().parent;
        let mut begun = None;
        let group = match stop {
            Stop::Group(signal) => Some(signal),
            Stop::Event(signal) => (signal != Signal::TRAP).then_some(signal),
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Happened(..) => None,
        };
        if let Some(signal) = group
            && task.process.job.stop(signal)
        {
            // (追う側が親なら、停止は追う側への知らせだけ)
            if parent == tracee.tracer() {
                task.process.job.reported();
            } else {
                begun = Some((signal, task.process.identity(&task.own)));
            }
        }
        self.tasks.put(task, Run::Traced);
        if let Some((signal, identity)) = begun {
            self.notify(None, identity, ticks, sake_linux_core::jobcontrol::Change::Stopped(signal));
        }
        if let Some(signal) = group {
            self.join_stop(pid, signal);
        }
        let (code, status) = stop.child(tracee.options().marks_calls);
        let process = self.pids.view(tracee.tracer()).shown(thread);
        self.tell_tracer(tracee.tracer(), Cause::Child { code, process, user, status, ticks });
    }

    /// プロセス `pid` の追われているスレッドのうち、止まっていないものを `signal` のグループの停止に加わらせる。
    pub(in crate::run) fn join_stop(&mut self, pid: u32, signal: Signal) {
        for thread in self.tasks.threads() {
            if self.tasks.process_of(thread) != Some(pid) {
                continue;
            }
            if let Some(table::Held { entry, .. }) = self.tasks.thread_mut(thread)
                && entry.strand.own.trace.is_some_and(|tracee| tracee.stopped().is_none())
            {
                entry.strand.signals.join_stop(signal);
            }
        }
    }

    /// プロセス `pid` に SIGCONT を送ったことを、PTRACE_SEIZE で追われているスレッドに知らせる。`caller` は表から外れている呼んだスレッド。
    pub(in crate::run) fn trap_continued(&mut self, pid: u32, caller: Option<&mut Task<M::Cpu>>) {
        if let Some(task) = caller
            && task.process.number() == pid
            && task.own.trace.is_some_and(|tracee| tracee.seized())
        {
            task.signals.join_stop(Signal::TRAP);
        }
        for thread in self.tasks.threads() {
            if self.tasks.process_of(thread) != Some(pid) {
                continue;
            }
            if let Some(table::Held { entry, .. }) = self.tasks.thread_mut(thread)
                && entry.strand.own.trace.is_some_and(|tracee| tracee.seized())
            {
                entry.strand.signals.join_stop(Signal::TRAP);
            }
        }
    }

    /// 追う側のプロセス `tracer` に SIGCHLD を送る。
    pub(in crate::run) fn tell_tracer(&mut self, tracer: u32, cause: Cause) {
        if let Some(leader) = self.tasks.leader(tracer)
            && let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(leader)
        {
            hear(&mut held.handlers, &mut entry.strand.signals, cause);
        }
    }

    /// 追われているスレッド `thread` に SIGKILL を送る。
    pub(super) fn kill_tracee(&mut self, thread: u32, cause: Cause) {
        if let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) {
            kill(&mut held.handlers, &mut entry.strand.signals, cause);
        }
    }

    /// 終わる長でないスレッドが追われていれば、追う側が受け取るまで終わり方を残し、SIGCHLD で知らせる。
    ///
    /// # 契約
    /// - 後: 追う側は、そのスレッドの番号で終わり方を受け取れる @test(ptrace_behaves_like_linux)
    pub(in crate::run) fn mourn(&mut self, thread: u32, own: &Thread, process: (u32, u32), end: &End) -> Result<(), End> {
        let (pid, group) = process;
        let Some(tracee) = own.trace else { return Ok(()) };
        if thread == pid {
            return Ok(());
        }
        let status = exit(end)?;
        let waited = Waited { word: status.word(), child: status.child(), user: own.user(), usage: own.used };
        self.mourned.push(Mourned { tracer: tracee.tracer(), thread, group, waited });
        let (code, value) = status.child();
        let ticks = sake_cpu::alu::low32(own.used.ticks());
        let process = self.pids.view(tracee.tracer()).shown(thread);
        self.tell_tracer(tracee.tracer(), Cause::Child { code, process, user: own.user(), status: value, ticks });
        Ok(())
    }

    /// 呼んだスレッド `task` を除くか含めて、プロセスの終わる長でないスレッドを [`Processes::mourn`] する。
    pub(in crate::run) fn mourn_siblings(&mut self, task: &Task<M::Cpu>, end: &End) -> Result<(), End> {
        let (pid, group) = (task.process.number(), task.process.member().group);
        self.mourn(task.thread, &task.own, (pid, group), end)?;
        for thread in self.tasks.siblings(pid) {
            let Some(entry) = self.tasks.sibling(pid, thread) else { return Err(state("数えたスレッドが無い")) };
            let own = entry.strand.own.clone();
            self.mourn(thread, &own, (pid, group), end)?;
        }
        Ok(())
    }

    /// 終わるプロセス `pid` の追っていたスレッドを放す。PTRACE_O_EXITKILL なら SIGKILL を送る。
    ///
    /// # 契約
    /// - 後: シグナルの停止に居たスレッドには、そのシグナルが届く @test(ptrace_behaves_like_linux)
    /// - 失敗: 変えうる self — 途中まで放して止まる (実行は終わる)
    pub(in crate::run) fn release_tracees(&mut self, pid: u32) -> Result<(), End> {
        for thread in self.tasks.tracees(pid) {
            self.abandon(thread)?;
        }
        self.mourned.retain(|mourned| mourned.tracer != pid);
        Ok(())
    }

    /// 追う側の終わったスレッド `thread` を放す。
    fn abandon(&mut self, thread: u32) -> Result<(), End> {
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return Ok(()) };
        let Some(tracee) = entry.strand.own.trace else { return Ok(()) };
        if tracee.options().kills_on_exit {
            kill(&mut held.handlers, &mut entry.strand.signals, Cause::Sent { process: Shown::default(), user: Global::new(0) });
        }
        Self::debuggee(&mut entry.strand.placed.cpu)?.step(None);
        // (追う側が待って受け取った停止のシグナルは、もう残っていない)
        if let Some(Stop::Signal(signal, origin)) = tracee.unreported() {
            entry.strand.own.onward = Some(Onward::Deliver(signal, origin));
        }
        release(&mut entry.strand.own, &mut entry.strand.signals, tracee.stopped());
        if entry.run == Run::Traced {
            entry.run = Run::Ready;
        }
        Ok(())
    }
}

/// SIGKILL を送る。
fn kill(handlers: &mut ProcessSignals, signals: &mut Signals, cause: Cause) {
    // (SIGKILL は列に残らなくても届くので、送った結果はどれでもよい)
    match signals.post(handlers, Signal::KILL, cause, Queue::Process) {
        Sent::Ends | Sent::Passed | Sent::Full => {}
    }
}
