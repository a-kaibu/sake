//! 追われているスレッド (ptrace) が止まる所と、再開した後の一歩。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_linux_core::ptrace::{Mode, Onward, Origin, Phase, Stop};

use crate::disk::Disk;
use crate::end::{End, Signal, state};
use crate::input::Input;
use crate::machine::{Debuggee, Interrupted, Machine};
use crate::signals::{Cause, Due, Fate, ProcessSignals, Queue, Sent, Signals};
use sake_linux_core::userns::{Global, Ids};
use crate::errno::Errno;
use crate::thread::Thread;
use super::options::{Options, Memories, Step};
use super::table::{self, Run, Task};
use super::{Processes, failure, hear};

mod requests;

/// `si_code`: 一命令ごとの停止が、システムコールの後 (TRAP_BRKPT)。
const AFTER_CALL: u32 = 1;
/// `si_code`: 一命令ごとの停止が、ゲストの関数へ入った後 (SIGTRAP)。
const AFTER_DELIVERY: u32 = 5;

impl<M: Machine> Processes<M> {
    /// `task` の CPU の、追う側が扱う状態。
    pub(super) fn debuggee(cpu: &mut M::Cpu) -> Result<&mut dyn Debuggee, End> {
        M::debuggee(cpu).ok_or(state("追えない CPU のスレッドが追われている"))
    }

    /// `task` を `stop` で止める。
    pub(super) fn trace_stop(task: &mut Task<M::Cpu>, stop: Stop) -> Result<Step, End> {
        Self::debuggee(&mut task.placed.cpu)?.step(None);
        let Some(tracee) = &mut task.own.trace else { return Err(state("追われていないスレッドが追う側を待つ")) };
        tracee.halt(stop);
        Ok(Step::Traced(stop))
    }

    /// 表から外れているスレッド `task` を追う側を待って止め、追う側に SIGCHLD で知らせる。
    pub(super) fn trace_halt(&mut self, task: Task<M::Cpu>, stop: Stop) {
        let (thread, user) = (task.thread, task.own.user());
        let ticks = sake_cpu::alu::low32(task.process.account.own.ticks());
        let tracee = task.own.trace;
        self.tasks.put(task, Run::Traced);
        let Some(tracee) = tracee else { return };
        let (code, status) = stop.child(tracee.options().marks_calls);
        if let Some(leader) = self.tasks.leader(tracee.tracer())
            && let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(leader)
        {
            hear(&mut held.handlers, &mut entry.strand.signals, Cause::Child { code, process: thread, user, status, ticks });
        }
    }

    /// システムコールの入りで止まるスレッドなら、止める。
    pub(super) fn enter_call(task: &mut Task<M::Cpu>) -> Option<Result<Step, End>> {
        let tracee = task.own.trace.as_mut()?;
        match tracee.mode() {
            Mode::Calls => tracee.advance(Phase::Entered),
            Mode::Step => {
                task.own.stepped = true;
                return None;
            }
            Mode::Run => return None,
        }
        Some(match Self::debuggee(&mut task.placed.cpu) {
            Ok(debuggee) => {
                debuggee.enter_call();
                Self::trace_stop(task, Stop::Entry)
            }
            Err(end) => Err(end),
        })
    }

    /// 命令へ戻る前の、追われている (か追われていた) スレッドの処理。`Some` なら、この一歩はそれで終わり。
    ///
    /// # 契約
    /// - 後: 追う側の注ぎ込んだシグナル、入りで止まった呼び出し、出と一命令ごとの停止の順に行う @test(ptrace_behaves_like_linux)
    /// - 失敗: 変えうる self, task — 途中まで処理して止まる (実行は終わる)
    pub(super) fn traced<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Option<Step>, End> {
        // (SIGKILL は何よりも先)
        if task.signals.killed(&task.process.handlers) {
            return Ok(None);
        }
        let users = disk.users.view(task.process.number()).users;
        if let Some(onward) = task.own.onward.take()
            && let Some(step) = self.onward(memories, task, onward, users)?
        {
            return Ok(Some(step));
        }
        let Some(tracee) = &mut task.own.trace else {
            task.own.stepped = false;
            // (入りで止まっている間に追うのをやめられた呼び出し)
            return if std::mem::take(&mut task.own.entered) { self.entered(memories, task, host, input, disk, options).map(Some) } else { Ok(None) };
        };
        let mode = tracee.mode();
        match tracee.phase() {
            Phase::Entered => {
                tracee.advance(if mode == Mode::Calls { Phase::Running } else { Phase::Outside });
                task.own.stepped = mode == Mode::Step;
                return self.entered(memories, task, host, input, disk, options).map(Some);
            }
            Phase::Running => {
                tracee.advance(Phase::Outside);
                if mode == Mode::Calls {
                    return Self::trace_stop(task, Stop::Exit).map(Some);
                }
            }
            Phase::Outside => {}
        }
        if std::mem::take(&mut task.own.stepped) {
            let cause = Cause::Trapped { code: AFTER_CALL, process: task.thread, user: task.own.user() };
            return Self::trace_stop(task, Stop::Signal(Signal::TRAP, Origin::Queued(cause))).map(Some);
        }
        Ok(None)
    }

    /// 入りで止まっていた呼び出しを行う。
    fn entered<H: Clock + Console + Control, I: Input, S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, host: &mut H, input: &mut I, disk: &mut Disk<S>, options: Options) -> Result<Step, End> {
        match Self::debuggee(&mut task.placed.cpu)?.call() {
            Some(request) => self.call(memories, task, host, input, disk, (options, request, None)),
            // (追う側が呼び出しを飛ばした。答えは追う側の置いたまま)
            None => Self::resume(memories, task),
        }
    }

    /// 追われているスレッド `thread` に SIGKILL を送る。
    pub(super) fn kill_tracee(&mut self, thread: u32, cause: Cause) {
        if let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) {
            kill(&mut held.handlers, &mut entry.strand.signals, cause);
        }
    }

    /// 終わるプロセス `pid` の追っていたスレッドを放す。PTRACE_O_EXITKILL なら SIGKILL を送る。
    ///
    /// # 契約
    /// - 後: シグナルの停止に居たスレッドには、そのシグナルが届く @test(ptrace_behaves_like_linux)
    /// - 失敗: 変えうる self — 途中まで放して止まる (実行は終わる)
    pub(super) fn release_tracees(&mut self, pid: u32) -> Result<(), End> {
        for thread in self.tasks.tracees(pid) {
            self.abandon(thread)?;
        }
        Ok(())
    }

    /// 追う側の終わったスレッド `thread` を放す。
    fn abandon(&mut self, thread: u32) -> Result<(), End> {
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return Ok(()) };
        let Some(tracee) = entry.strand.own.trace else { return Ok(()) };
        if tracee.options().kills_on_exit {
            kill(&mut held.handlers, &mut entry.strand.signals, Cause::Sent { process: 0, user: Global::new(0) });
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

    /// 追う側の再開が注ぎ込んだシグナルを扱う。
    fn onward(&self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, onward: Onward, users: Ids) -> Result<Option<Step>, End> {
        let (signal, origin) = match onward {
            Onward::Nothing => return Ok(None),
            Onward::Queue(signal, cause) => {
                // (止まった所の次の停止で、もう一度知らせる)
                let _sent = task.signals.post(&mut task.process.handlers, signal, cause, Queue::Thread);
                return Ok(None);
            }
            Onward::Deliver(signal, origin) => (signal, origin),
        };
        let cause = origin.cause();
        // (命令の例外は、止めていても無視していても、追う側が注ぎ込めば既定の動作になる)
        let Some(due) = task.signals.inject(&mut task.process.handlers, signal, cause) else { return Ok(None) };
        Ok(match due {
            Due::Ends(signal) => Some(Step::Over(End::Signaled(signal))),
            Due::Stops(signal) => {
                if task.own.trace.is_some() {
                    Some(Self::trace_stop(task, Stop::Group(signal))?)
                } else if self.discards_stop(task, signal) {
                    None
                } else {
                    Some(Step::Halt(signal))
                }
            }
            Due::Catch(signal, _) | Due::Reports(signal, _) => {
                Self::settle_call(task, Some(Signals::restarts(&task.process.handlers, signal)));
                let cause = match origin {
                    Origin::Instruction(_) => None,
                    Origin::Queued(cause) => Some(cause),
                };
                if let Some(end) = Self::signalled(memories, task, signal, cause, users)? {
                    return Ok(Some(Step::Over(end)));
                }
                // (一命令ごとの実行は、関数の最初の命令の前でも止まる)
                if task.own.trace.is_some_and(|tracee| tracee.mode() == Mode::Step) {
                    let cause = Cause::Trapped { code: AFTER_DELIVERY, process: task.thread, user: task.own.user() };
                    Some(Self::trace_stop(task, Stop::Signal(Signal::TRAP, Origin::Queued(cause)))?)
                } else {
                    None
                }
            }
        })
    }

    /// 命令の失敗のシグナル `signal`。追われていれば、配る前に止まる。
    pub(super) fn faulted(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, signal: Signal, users: Ids) -> Result<Step, End> {
        if !task.signals.traced() {
            return Self::failed(memories, task, signal, users);
        }
        // (止めているか無視している例外は、動作を既定に戻して止めるのをやめる)
        if task.signals.fate(&task.process.handlers, signal) == Fate::Ends && !task.process.handlers.defaults(signal) {
            task.process.handlers.surrender(signal);
            task.signals.block(crate::signals::Change::Unblock, signal.bit());
        }
        let cause = Self::debuggee(&mut task.placed.cpu)?.fault();
        memories.spaces.of(task.placed.process).resume(task.placed.thread)?;
        Self::trace_stop(task, Stop::Signal(signal, Origin::Instruction(cause)))
    }

    /// 追われているスレッドの中断した呼び出しの答えを `kind` にする。やり直すかは、後で [`Processes::settle_call`] が決める。
    pub(super) fn suspend_call(task: &mut Task<M::Cpu>, kind: Interrupted) {
        M::answer(&mut task.placed.cpu, kind.value());
        task.own.interrupted = true;
    }

    /// 中断した呼び出しを、配るシグナルに合わせて、やり直すか EINTR にする。`handled` は関数が受けるときの `SA_RESTART`。
    ///
    /// # 契約
    /// - 後: Linux の `do_signal` と同じ選び方。追う側がレジスタを替えていれば何もしない @test(ptrace_behaves_like_linux)
    pub(super) fn settle_call(task: &mut Task<M::Cpu>, handled: Option<bool>) {
        if !std::mem::take(&mut task.own.interrupted) {
            return;
        }
        let Some(debuggee) = M::debuggee(&mut task.placed.cpu) else { return };
        let Some(kind) = debuggee.interrupted() else {
            task.own.resumable = None;
            return;
        };
        match (kind, handled) {
            (Interrupted::Restart, Some(true)) | (Interrupted::Restart | Interrupted::Unhandled, None) => debuggee.call_again(),
            (Interrupted::Block, None) => {
                debuggee.call_rest();
                return;
            }
            (Interrupted::Restart | Interrupted::Unhandled | Interrupted::Block, Some(_)) => M::answer(&mut task.placed.cpu, failure(Errno::Interrupted)),
        }
        task.own.resumable = None;
    }

    /// 実行するファイルを入れ替えた、追われているスレッドに、SIGTRAP を残す。
    pub(super) fn trace_executed(task: &mut Task<M::Cpu>) {
        if task.own.trace.is_none() {
            return;
        }
        if let Some(debuggee) = M::debuggee(&mut task.placed.cpu) {
            debuggee.executed();
        }
        let cause = Cause::Sent { process: task.thread, user: task.own.user() };
        let _sent = task.signals.post(&mut task.process.handlers, Signal::TRAP, cause, Queue::Thread);
    }
}

/// `strand` を追うのをやめる。`stop` はやめる前に止まっていた理由。入りで止まっていた呼び出しは、この後で行う。
///
/// # 契約
/// - 後: グループの停止に居たスレッドは、止まったまま @test(ptrace_behaves_like_linux)
pub(super) fn release(own: &mut Thread, signals: &mut Signals, stop: Option<Stop>) {
    if let Some(Stop::Group(signal)) = stop {
        own.onward = Some(Onward::Deliver(signal, Origin::Queued(Cause::Kernel)));
    }
    if let Some(tracee) = own.trace.take() {
        own.entered = tracee.phase() == Phase::Entered;
    }
    signals.trace(false);
}

/// SIGKILL を送る。
fn kill(handlers: &mut ProcessSignals, signals: &mut Signals, cause: Cause) {
    // (SIGKILL は列に残らなくても届くので、送った結果はどれでもよい)
    match signals.post(handlers, Signal::KILL, cause, Queue::Process) {
        Sent::Ends | Sent::Passed | Sent::Full => {}
    }
}
