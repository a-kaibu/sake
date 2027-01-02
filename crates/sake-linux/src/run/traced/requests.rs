//! `ptrace` の頼みを行う。

use sake_linux_core::userns::places::Asker;
use sake_linux_core::userns::table::Users;
use sake_linux_core::ptrace::{Mode, Options, Request, Stop, Tracee};
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};

use crate::calls::Tracing;
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::signals::Cause;
use super::super::options::Memories;
use super::super::table::{self, Run, Task};
use super::super::{Processes, failure};
use super::release;

mod access;
mod attach;
mod inquiry;
mod queue;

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
    pub(in crate::run) fn ptrace(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, asked: Tracing, spaces: &Users) -> Result<Result<u64, Case>, End> {
        let Tracing { request, thread, address, data } = asked;
        let caller = task.process.number();
        // (番号の意味は、呼んだプロセスの CPU の形で決まる)
        let wanted = Request::numbered(M::ABI.layout(), request);
        let may_suspend = Self::may_suspend(task, spaces);
        if wanted == Some(Request::TraceMe) {
            return Ok(self.trace_me(task, spaces));
        }
        if wanted == Some(Request::Attach) {
            return self.attach(task, thread, None, spaces);
        }
        if wanted == Some(Request::Seize) {
            return self.attach(task, thread, Some((address, data)), spaces);
        }
        let Some(tracee) = self.tasks.tracee_of(thread, caller) else { return Ok(Ok(failure(Errno::NoProcess))) };
        let cause = Cause::Sent { process: self.pids.view(thread).shown(caller), user: task.own.user() };
        if wanted == Some(Request::Kill) {
            self.kill_tracee(thread, cause);
            return Ok(Ok(0));
        }
        if wanted == Some(Request::Interrupt) {
            return Ok(Ok(match self.interrupt(thread, tracee) {
                Ok(()) => 0,
                Err(errno) => failure(errno),
            }));
        }
        // (出来事を待っている間は、止まっていないのと同じ)
        let Some(stop) = tracee.answering() else { return Ok(Ok(failure(Errno::NoProcess))) };
        let Some(wanted) = wanted else { return Ok(Err(Case::Trace)) };
        let asking = Asking { thread, address, data, tracee, stop };
        let answer = match wanted {
            Request::TraceMe | Request::Attach | Request::Seize | Request::Interrupt | Request::Kill => return Err(state("先に扱う頼み")),
            Request::Continue => self.go_on(memories, asking, (Mode::Run, cause))?,
            Request::Calls => self.go_on(memories, asking, (Mode::Calls, cause))?,
            Request::Step => self.go_on(memories, asking, (Mode::Step, cause))?,
            Request::Detach => self.detach(asking, cause)?,
            Request::Listen => self.listen(asking)?,
            Request::Peek => self.peek_word(memories, task, asking)?,
            Request::Poke => self.poke_word(memories, asking)?,
            Request::Registers => self.get_registers(memories, task, asking)?,
            Request::SetRegisters => self.set_registers(memories, task, asking)?,
            Request::PeekUser => self.peek_user(memories, task, asking)?,
            Request::PokeUser => self.poke_user(asking)?,
            Request::SetOptions => self.set_options(asking, may_suspend),
            Request::EventMessage => Self::event_message(memories, task, asking)?,
            Request::Information => self.information_of(memories, task, asking, spaces.view(caller).users)?,
            Request::SetInformation => self.set_information(memories, task, asking)?,
            Request::PeekInformation => self.peek_information(memories, task, asking, spaces.view(caller).users)?,
            Request::Mask => self.get_mask(memories, task, asking)?,
            Request::SetMask => self.set_mask(memories, task, asking)?,
            Request::RegisterSet => self.get_register_set(memories, task, asking)?,
            Request::SetRegisterSet => self.set_register_set(memories, task, asking)?,
            Request::CallInformation => self.call_information(memories, task, asking)?,
            Request::Floats(set) => self.get_floats(memories, task, asking, set)?,
            Request::SetFloats(set) => self.set_floats(memories, task, asking, set)?,
            Request::Absent => Err(Errno::Io.into()),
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
        self.restart(asking, (mode, cause), code.as_deref())
    }

    /// 追うのをやめて再開する。
    fn detach(&mut self, asking: Asking, cause: Cause) -> Answer {
        let restarted = self.restart(asking, (Mode::Run, cause), None)?;
        if restarted.is_ok()
            && let Some(held) = self.tasks.thread_mut(asking.thread)
        {
            release(&mut held.entry.strand.own, &mut held.entry.strand.signals, Some(asking.stop));
        }
        Ok(restarted)
    }

    /// 追う側の指示を残して実行待ちにする。`next` は一命令ごとに止まるときの次の命令のバイト。
    fn restart(&mut self, asking: Asking, (mode, cause): (Mode, Cause), next: Option<&[u8]>) -> Answer {
        let mut moving = asking.tracee;
        let onward = match moving.resume(mode, asking.data, cause) {
            Ok(onward) => onward,
            Err(errno) => return Ok(Err(errno.into())),
        };
        let Some(held) = self.tasks.thread_mut(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        held.entry.strand.own.onward = Some(onward);
        held.entry.strand.own.trace = Some(moving);
        Self::debuggee(&mut held.entry.strand.placed.cpu)?.step(next);
        held.entry.run = Run::Ready;
        Ok(Ok(0))
    }

    /// PTRACE_INTERRUPT。止まっていても、次に走り出すときに止まる。
    fn interrupt(&mut self, thread: u32, tracee: Tracee) -> Result<(), Errno> {
        if !tracee.seized() {
            return Err(Errno::Io);
        }
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return Err(Errno::NoProcess) };
        // (グループの停止の中の割り込みは、その停止をもう一度知らせる)
        entry.strand.signals.join_stop(held.job.halted().absent(Absent::Omitted, Signal::TRAP));
        Ok(())
    }

    /// PTRACE_LISTEN。
    fn listen(&mut self, asking: Asking) -> Answer {
        let mut listening = asking.tracee;
        if let Err(errno) = listening.listen() {
            return Ok(Err(errno.into()));
        }
        let Some(held) = self.tasks.thread_mut(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        held.entry.strand.own.trace = Some(listening);
        Ok(Ok(0))
    }

    /// PTRACE_SETOPTIONS。
    fn set_options(&mut self, asking: Asking, may_suspend: bool) -> Result<u64, Refusal> {
        let options = Options::parsed(asking.data)?;
        if options.suspends_seccomp && !may_suspend {
            return Err(Errno::NotPermitted.into());
        }
        let mut changed = asking.tracee;
        changed.set_options(options);
        if let Some(held) = self.tasks.thread_mut(asking.thread) {
            held.entry.strand.own.trace = Some(changed);
        }
        Ok(0)
    }

    /// `task` が、追う相手の seccomp を止められるか (PTRACE_O_SUSPEND_SECCOMP)。始めの名前空間の CAP_SYS_ADMIN を持ち、自分は縛られず、
    /// 自分の seccomp を止められてもいないときだけ。
    pub(super) fn may_suspend(task: &Task<M::Cpu>, users: &Users) -> bool {
        let privileged = task.own.user().number() == 0 && users.number(task.process.number()).is_none();
        let suspended = task.own.trace.is_some_and(|tracee| tracee.options().suspends_seccomp);
        privileged && task.own.confinement.mode() == 0 && !suspended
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

    /// 呼んだスレッドの `at` から `bytes` の全てを読む。読めなければ EFAULT。
    pub(super) fn take(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, at: u64, bytes: &mut [u8]) -> Result<Result<(), Errno>, End> {
        let mut memory = memories.of(task.placed.process)?;
        Ok(if M::ABI.reaches(at, len64(bytes.len())) && memory.copy_in(at, bytes)? == bytes.len() { Ok(()) } else { Err(Errno::BadAddress) })
    }

    /// PTRACE_TRACEME。
    fn trace_me(&self, task: &mut Task<M::Cpu>, users: &Users) -> Result<u64, Case> {
        if task.own.trace.is_some() {
            return Ok(failure(Errno::NotPermitted));
        }
        let parent = task.process.member().parent;
        // (実行の外の親は、追えない)
        let Some(leader) = self.tasks.leader(parent).and_then(|leader| self.tasks.thread(leader)) else { return Err(Case::OtherProcess) };
        let (held, entry) = leader;
        // (親の権限が子に届かなければ、追わせない)
        let asker = Asker { process: parent, user: held.identity(&entry.strand.own).user };
        if !users.reach(asker, task.process.number()).covers() {
            return Ok(failure(Errno::NotPermitted));
        }
        task.own.trace = Some(Tracee::new(parent));
        task.signals.trace(true);
        Ok(0)
    }
}
