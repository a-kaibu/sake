//! `ptrace` の頼みを行う。

use sake_linux_core::ptrace::{Mode, Options, Asked, Request, Stop, Tracee};
use sake_mem::guest::len64;

use crate::calls::Tracing;
use crate::end::{Case, End, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::signals::Cause;
use super::super::options::Memories;
use super::super::table::{Run, Task};
use super::super::{Processes, failure};
use super::release;

mod access;

/// 頼みを断る理由。
pub(super) enum Refusal {
    /// 呼んだ側にこの失敗を返す。
    Errno(Errno),
    /// 扱わない使い方。
    Case(Case),
}

impl From<Errno> for Refusal {
    fn from(errno: Errno) -> Refusal {
        Refusal::Errno(errno)
    }
}

/// 止まっているスレッドへの頼みの答え。
pub(super) type Answer = Result<Result<u64, Refusal>, End>;

/// 止まっているスレッドへの頼み。
#[derive(Clone, Copy)]
pub(super) struct Asking {
    /// 追われているスレッドの番号。
    thread: u32,
    address: u64,
    data: u64,
    tracee: Tracee,
    stop: Stop,
}

impl<M: Machine> Processes<M> {
    /// `task` の呼んだ `ptrace` を行い、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 扱わない頼みと旗は `Case`
    /// - 後: 追っていないか止まっていないスレッドは ESRCH @test(ptrace_behaves_like_linux)
    /// - 失敗: 変えうる self, task — 途中まで書いて断る
    pub(in crate::run) fn ptrace(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, asked: Tracing) -> Result<Result<u64, Case>, End> {
        let Tracing { request, thread, address, data } = asked;
        let caller = task.process.number();
        let wanted = Request::numbered(request);
        if wanted == Some(Request::TraceMe) {
            return Ok(self.trace_me(task));
        }
        let Some(tracee) = self.tasks.tracee_of(thread, caller) else { return Ok(Ok(failure(Errno::NoProcess))) };
        let cause = Cause::Sent { process: caller, user: task.own.user() };
        if wanted == Some(Request::Kill) {
            self.kill_tracee(thread, cause);
            return Ok(Ok(0));
        }
        let Some(stop) = tracee.stopped() else { return Ok(Ok(failure(Errno::NoProcess))) };
        let Some(wanted) = wanted else { return Ok(Err(Case::Trace)) };
        let asking = Asking { thread, address, data, tracee, stop };
        let answer = match wanted {
            Request::TraceMe | Request::Kill => return Err(state("先に扱う頼み")),
            Request::Continue => self.go_on(memories, asking, (Mode::Run, cause))?,
            Request::Calls => self.go_on(memories, asking, (Mode::Calls, cause))?,
            Request::Step => self.go_on(memories, asking, (Mode::Step, cause))?,
            Request::Detach => self.detach(asking, cause)?,
            Request::Peek => self.peek_word(memories, task, asking)?,
            Request::Poke => self.poke_word(memories, asking)?,
            Request::Registers => self.get_registers(memories, task, asking)?,
            Request::SetRegisters => self.set_registers(memories, task, asking)?,
            Request::PeekUser => self.peek_user(memories, task, asking)?,
            Request::PokeUser => self.poke_user(asking)?,
            Request::SetOptions => self.set_options(asking),
            Request::EventMessage => Self::event_message(memories, task, asking)?,
            Request::Information => self.information_of(memories, task, asking)?,
        };
        Ok(match answer {
            Ok(value) => Ok(value),
            Err(Refusal::Errno(errno)) => Ok(failure(errno)),
            Err(Refusal::Case(case)) => Err(case),
        })
    }

    /// 止まっているスレッドを `mode` で再開する。
    fn go_on(&mut self, memories: &mut Memories<'_, M::Region>, asking: Asking, (mode, cause): (Mode, Cause)) -> Answer {
        let code = if mode == Mode::Step { Some(self.upcoming(memories, asking.thread)?) } else { None };
        let mut moving = asking.tracee;
        let onward = match moving.resume(mode, asking.data, cause) {
            Ok(onward) => onward,
            Err(errno) => return Ok(Err(errno.into())),
        };
        let Some(held) = self.tasks.thread_mut(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        held.entry.strand.own.onward = Some(onward);
        held.entry.strand.own.trace = Some(moving);
        Self::debuggee(&mut held.entry.strand.placed.cpu)?.step(code.as_deref());
        held.entry.run = Run::Ready;
        Ok(Ok(0))
    }

    /// 追うのをやめて再開する。
    fn detach(&mut self, asking: Asking, cause: Cause) -> Answer {
        let mut moving = asking.tracee;
        let onward = match moving.resume(Mode::Run, asking.data, cause) {
            Ok(onward) => onward,
            Err(errno) => return Ok(Err(errno.into())),
        };
        let Some(held) = self.tasks.thread_mut(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        held.entry.strand.own.onward = Some(onward);
        held.entry.strand.own.trace = Some(moving);
        Self::debuggee(&mut held.entry.strand.placed.cpu)?.step(None);
        release(&mut held.entry.strand.own, &mut held.entry.strand.signals, Some(asking.stop));
        held.entry.run = Run::Ready;
        Ok(Ok(0))
    }

    /// PTRACE_SETOPTIONS。
    fn set_options(&mut self, asking: Asking) -> Result<u64, Refusal> {
        match Options::parsed(asking.data)? {
            Asked::Options(options) => {
                let mut changed = asking.tracee;
                changed.set_options(options);
                if let Some(held) = self.tasks.thread_mut(asking.thread) {
                    held.entry.strand.own.trace = Some(changed);
                }
                Ok(0)
            }
            Asked::Unmeasured => Err(Refusal::Case(Case::Trace)),
        }
    }

    /// PTRACE_GETEVENTMSG。
    fn event_message(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let bytes = M::ABI.encode(&[asking.stop.message()]);
        Self::put(memories, task, asking.data, &bytes)
    }

    /// 呼んだスレッドの `at` に `bytes` を書く。書けなければ EFAULT。
    pub(super) fn put(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, at: u64, bytes: &[u8]) -> Answer {
        let mut memory = memories.of(task.placed.process)?;
        Ok(if M::ABI.reaches(at, len64(bytes.len())) && memory.copy_out(at, bytes)? == bytes.len() { Ok(0) } else { Err(Errno::BadAddress.into()) })
    }

    /// PTRACE_TRACEME。
    fn trace_me(&self, task: &mut Task<M::Cpu>) -> Result<u64, Case> {
        if task.own.trace.is_some() {
            return Ok(failure(Errno::NotPermitted));
        }
        // (長でないスレッドを追うのは扱わない)
        if task.thread != task.process.number() {
            return Err(Case::Trace);
        }
        let parent = task.process.member().parent;
        // (実行の外の親は、追えない)
        if self.tasks.get(parent).is_none() {
            return Err(Case::OtherProcess);
        }
        task.own.trace = Some(Tracee::new(parent));
        task.signals.trace(true);
        Ok(0)
    }
}
