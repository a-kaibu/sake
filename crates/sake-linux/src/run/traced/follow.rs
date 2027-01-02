//! 追われているスレッドの作る子と、新しいプログラムを、追う側に知らせる。

use sake_linux_core::pidns::Shown;
use sake_linux_core::userns::Global;
use sake_linux_core::ptrace::{Birth, Event, Happening, Stop};

use crate::calls::{Kind, Sharing, Spawn};
use crate::end::{End, Signal};
use crate::machine::Machine;
use crate::signals::{Cause, ProcessSignals, Queue, Sent};
use crate::thread::{Answering, Thread};
use super::super::options::{Memories, Step};
use super::super::table::{Strand, Task};
use super::super::Processes;

/// `spawn` の作り方のうち、追う側に関わること。
const fn birth(spawn: Spawn) -> Birth {
    let vfork = matches!(spawn.kind, Kind::Process { sharing: Sharing::CopyAndWait | Sharing::Borrow, .. });
    Birth { thread: matches!(spawn.kind, Kind::Thread), vfork, untraced: spawn.untraced, asks: spawn.asks_trace }
}

impl<M: Machine> Processes<M> {
    /// 追われているスレッド `task` が `spawn` で番号 `child` の子を作った。出来事を知らせ、答えは知らせの後で戻す。
    ///
    /// # 契約
    /// - 後: 旗の知らせがあれば親は出来事で止まり、vfork なら子がメモリを手放すまで待つ @test(ptrace_behaves_like_linux)
    pub(in crate::run) fn follow(&self, task: &mut Task<M::Cpu>, spawn: Spawn, (child, seen): (u32, u32)) -> Result<Step, End> {
        let Some(tracee) = task.own.trace else { return Err(crate::end::state("追われていないスレッドの子を追う")) };
        let birth = birth(spawn);
        // (出来事で止まる間のレジスタは、まだ呼び出しの中)
        Self::debuggee(&mut task.placed.cpu)?.enter_call();
        task.own.answering = Some(Answering { value: seen.into(), vfork: birth.vfork.then_some(child), suspended: true });
        match tracee.options().follows(birth).report {
            Some(born) => Self::trace_stop(task, Stop::Happened(Happening::Born(born, self.pids.view(tracee.tracer()).shown(child)))),
            None => Ok(Step::Again),
        }
    }

    /// `parent` を追う側が、作ったばかりの `child` も追うなら追う。PTRACE_SEIZE なら PTRACE_EVENT_STOP、他は SIGSTOP で止まる。
    ///
    /// # 契約
    /// - 後: 旗の知らせる子と CLONE_PTRACE の子は、同じ追う側が追う @test(ptrace_behaves_like_linux)
    pub(in crate::run) fn adopt(parent: &Thread, spawn: Spawn, child: &mut Strand<M::Cpu>, handlers: &mut ProcessSignals) {
        let Some(tracee) = parent.trace else { return };
        if !tracee.options().follows(birth(spawn)).traced {
            return;
        }
        child.own.trace = Some(tracee.inherited());
        child.signals.trace(true);
        if tracee.seized() {
            child.signals.join_stop(Signal::TRAP);
        } else {
            match child.signals.post(handlers, Signal::STOP, Cause::Sent { process: Shown::default(), user: Global::new(0) }, Queue::Thread) {
                Sent::Ends | Sent::Passed | Sent::Full => {}
            }
        }
    }

    /// 知らせの後で戻す答えがあれば、vfork の子を待ってから戻す。`Some` なら、この一歩はそれで終わり。
    pub(super) fn answer_told(&self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>) -> Result<Option<Step>, End> {
        let Some(answering) = task.own.answering else { return Ok(None) };
        if let Some(child) = answering.vfork {
            if self.awaits(task.thread) {
                return Ok(Some(Step::Suspend));
            }
            task.own.answering = Some(Answering { vfork: None, ..answering });
            if let Some(tracee) = task.own.trace.filter(|tracee| tracee.options().events.wants(Event::VforkDone)) {
                let done = Happening::VforkDone(self.pids.view(tracee.tracer()).shown(child));
                return Self::trace_stop(task, Stop::Happened(done)).map(Some);
            }
        }
        task.own.answering = None;
        M::answer(&mut task.placed.cpu, answering.value);
        M::returned(&mut task.placed.cpu);
        if answering.suspended {
            Self::resume(memories, task)?;
        }
        Ok(None)
    }

    /// 実行するファイルを入れ替えた、追われているスレッドの知らせ。`former` は替わる前の番号。止まるならその理由を返す。
    ///
    /// # 契約
    /// - 後: TRACEEXEC があれば出来事で止まり、無ければ PTRACE_SEIZE でない相手に SIGTRAP が残る @test(ptrace_behaves_like_linux)
    pub(in crate::run) fn trace_executed(&self, task: &mut Task<M::Cpu>, (former, own): (u32, Shown)) -> Result<Option<Stop>, End> {
        let Some(tracee) = task.own.trace else { return Ok(None) };
        let debuggee = Self::debuggee(&mut task.placed.cpu)?;
        debuggee.executed();
        if tracee.options().events.wants(Event::Exec) {
            debuggee.enter_call();
            // (新しいプログラムの空間は、止まっていない)
            task.own.answering = Some(Answering { value: 0, vfork: None, suspended: false });
            let former = self.pids.view(tracee.tracer()).shown(former);
            return Ok(Some(Stop::Happened(Happening::Exec(former))));
        }
        if !tracee.seized() {
            let cause = Cause::Sent { process: own, user: task.own.user() };
            let _sent = task.signals.post(&mut task.process.handlers, Signal::TRAP, cause, Queue::Thread);
        }
        Ok(None)
    }

    /// スレッド `parent` の vfork した子が、まだメモリを手放していないか。
    fn awaits(&self, parent: u32) -> bool {
        self.tasks.threads().into_iter().any(|thread| self.tasks.thread(thread).is_some_and(|(_, entry)| entry.strand.lease == super::super::table::Lease::Waited { parent }))
    }
}
