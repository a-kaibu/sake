//! 追われているスレッドの終わりの知らせ (PTRACE_EVENT_EXIT)。

use sake_linux_core::ptrace::{Event, Happening, Stop};

use crate::end::{Case, End, Unsupported};
use crate::machine::Machine;
use crate::signals::Cause;
use crate::thread::{Departure, Parting, Thread};
use super::super::options::Step;
use super::super::table::{Run, Task};
use super::super::{Processes, exit};

/// `ptrace` の番号。
const PTRACE: u32 = 26;

/// `own` のスレッドは、終わりの知らせを頼まれて追われているか。
fn told(own: &Thread) -> bool {
    own.trace.is_some_and(|tracee| tracee.options().events.wants(Event::Exit))
}

/// `departure` で終わるスレッドの知らせの停止。
fn stop(departure: Departure) -> Result<Stop, End> {
    Ok(Stop::Happened(Happening::Exit(exit(&departure.end())?.word())))
}

impl<M: Machine> Processes<M> {
    /// 終了の呼び出しで知らせの停止に入るなら、レジスタを呼び出しの中の状態にする。
    pub(in crate::run) fn leaving_call(task: &mut Task<M::Cpu>) -> Result<(), End> {
        if told(&task.own) {
            Self::debuggee(&mut task.placed.cpu)?.enter_call();
        }
        Ok(())
    }

    /// `step` が `task` のスレッドかプロセスを終わらせるとき、知らせを頼んだ追う側が居れば、先にそのスレッドを知らせの停止に止める。
    ///
    /// # 契約
    /// - 後: 知らせの要るスレッドは知らせで止まり、プロセスが終わるなら他のスレッドは走らない @test(ptrace_behaves_like_linux)
    pub(in crate::run) fn part(&mut self, task: &mut Task<M::Cpu>, step: Step) -> Result<Step, End> {
        if task.own.parting.is_some() {
            return Ok(step);
        }
        let pid = task.process.number();
        let (departure, group) = match step {
            Step::Over(End::Exited(code)) => (Departure::Exited(code), true),
            Step::Over(End::Signaled(signal)) => (Departure::Signaled(signal), true),
            Step::Left(departure) => (departure, false),
            Step::Again | Step::Wait(_) | Step::Suspend | Step::Block(_) | Step::Over(_) | Step::Halt(_) | Step::Traced(_) => return Ok(step),
        };
        let siblings = if group { self.tasks.siblings(pid) } else { Vec::new() };
        let waiting = siblings.iter().any(|thread| self.tasks.sibling_mut(pid, *thread).is_some_and(|entry| told(&entry.strand.own)));
        if !told(&task.own) && !waiting {
            return Ok(step);
        }
        let parting = Parting { departure, group };
        for thread in siblings {
            self.hold(pid, thread, parting)?;
        }
        task.own.parting = Some(parting);
        if told(&task.own) { Self::trace_stop(task, stop(departure)?) } else { Ok(Step::Suspend) }
    }

    /// プロセス `pid` の他のスレッド `thread` を、`parting` の終わりで走らないようにする。知らせを頼まれていれば知らせの停止に止める。
    fn hold(&mut self, pid: u32, thread: u32, parting: Parting) -> Result<(), End> {
        let stop = stop(parting.departure)?;
        let Some(entry) = self.tasks.sibling_mut(pid, thread) else { return Ok(()) };
        entry.strand.own.parting = Some(parting);
        let Some(mut tracee) = entry.strand.own.trace.filter(|tracee| tracee.options().events.wants(Event::Exit)) else {
            entry.run = Run::Suspended;
            return Ok(());
        };
        Self::debuggee(&mut entry.strand.placed.cpu)?.step(None);
        tracee.halt(stop);
        entry.strand.own.trace = Some(tracee);
        entry.run = Run::Traced;
        let (code, status) = stop.child(tracee.options().marks_calls);
        let ticks = sake_cpu::alu::low32(entry.strand.own.used.ticks());
        let user = entry.strand.own.user();
        let process = self.pids.view(tracee.tracer()).shown(thread);
        self.tell_tracer(tracee.tracer(), Cause::Child { code, process, user, status, ticks });
        Ok(())
    }

    /// 知らせを終えて再開されたスレッド `task` の終わり。プロセスの終わりは、知らせで止まるスレッドが他に無くなってから。
    pub(super) fn parted(&mut self, task: &Task<M::Cpu>, parting: Parting) -> Step {
        let pid = task.process.number();
        let held = parting.group && self.tasks.siblings(pid).into_iter().any(|thread| self.tasks.sibling_mut(pid, thread).is_some_and(|entry| entry.run == Run::Traced && entry.strand.own.parting.is_some()));
        if parting.group && !held { Step::Over(parting.departure.end()) } else { Step::Left(parting.departure) }
    }

    /// プロセス `pid` の他のスレッドに、終わりの知らせを頼まれて追われているものがあれば、扱わない使い方として止める。
    pub(in crate::run) fn refuse_silent_exits(&mut self, pid: u32) -> Result<(), End> {
        let wanted = self.tasks.siblings(pid).into_iter().any(|thread| self.tasks.sibling_mut(pid, thread).is_some_and(|entry| told(&entry.strand.own)));
        if wanted { Err(End::Unsupported(Unsupported::Use { call: PTRACE, case: Case::Trace })) } else { Ok(()) }
    }
}
