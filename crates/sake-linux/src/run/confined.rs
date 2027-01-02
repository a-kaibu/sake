//! seccomp の縛りを、呼び出しを始める前に当てる。

use sake_linux_core::seccomp::{Action, Confinement, Data, Refused};
use sake_linux_core::signals::Cause;
use sake_linux_core::ptrace::{Event, Phase, Stop};

use super::options::{Memories, Step};
use super::{Processes, failure};
use crate::calls::numbers::numbered;
use crate::calls::{Call, Confining, Request, Unsynchronized};
use crate::end::{End, Signal};
use crate::errno::Errno;
use crate::machine::{Machine, Return};
use crate::run::table::Task;
use crate::thread::Departure;

impl<M: Machine> Processes<M> {
    /// 厳しい縛りで行える呼び出し (read・write・exit と、関数から戻る呼び出し)。i386 の戻る呼び出しは sigreturn の方。
    fn strictly_allowed(number: u32) -> bool {
        let plain = match M::ABI {
            crate::abi::Abi::I386 => Return::Plain,
            crate::abi::Abi::X64 | crate::abi::Abi::Arm64 => Return::Detailed,
        };
        M::returning(number) == Some(plain) || matches!(numbered(M::ABI, number), Some(Call::Read | Call::Write | Call::Exit))
    }

    /// `task` の seccomp の縛りが、呼び出し `request` を行わせないなら、その次の一歩。
    ///
    /// # 契約
    /// - 後: 許せば `None`。断れば、濾過の扱いの通りに、答えるか、SIGSYS を残すか、終わらせる @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる memories, task — 途中まで処理して止まる (実行は終わる)
    pub(super) fn confined(memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, request: &Request) -> Result<Option<Step>, End> {
        let after_trace = std::mem::take(&mut task.own.rechecking);
        // (追う側が PTRACE_O_SUSPEND_SECCOMP で止めている)
        if task.own.trace.is_some_and(|tracee| tracee.options().suspends_seccomp) {
            return Ok(None);
        }
        let filters = match &task.own.confinement {
            Confinement::Open => return Ok(None),
            Confinement::Strict => {
                if Self::strictly_allowed(request.number) {
                    return Ok(None);
                }
                return Self::kill_thread(task, Signal::KILL).map(Some);
            }
            Confinement::Filtered(filters) => filters,
        };
        let architecture = M::ABI.layout().architecture();
        let verdict = filters.answer(&Data { number: request.number, architecture, pointer: request.counter, arguments: request.arguments });
        let value = match verdict.action() {
            Action::Allow | Action::Log => return Ok(None),
            Action::Errno(errno) => 0u64.wrapping_sub(errno.into()),
            // (追う側の知らせの後の確かめ直し)
            Action::Trace(_) if after_trace => return Ok(None),
            Action::Trace(data) => match &mut task.own.trace {
                Some(tracee) if tracee.options().events.wants(Event::Seccomp) => {
                    tracee.advance(Phase::Filtered);
                    Self::debuggee(&mut task.placed.cpu)?.enter_call();
                    return Self::trace_stop(task, Stop::Happened(Event::Seccomp, data.into())).map(Some);
                }
                // (知らせを頼んだ追う側が居ない)
                Some(_) | None => failure(Errno::NoCall),
            },
            // (見張るプロセスが居ない)
            Action::Notify => failure(Errno::NoCall),
            Action::Trap(data) => {
                let cause = Cause::Syscall { data, address: request.counter, number: request.number, architecture };
                if task.own.trace.is_some() {
                    Self::debuggee(&mut task.placed.cpu)?.rollback();
                }
                task.signals.force(&mut task.process.handlers, Signal::SYSTEM_CALL, cause);
                M::returned(&mut task.placed.cpu);
                return Self::resume(memories, task).map(Some);
            }
            Action::KillThread => return Self::kill_thread(task, Signal::SYSTEM_CALL).map(Some),
            Action::KillProcess => return Ok(Some(Step::Over(End::Signaled(Signal::SYSTEM_CALL)))),
        };
        Self::answer(memories, task, value).map(Some)
    }

    /// 呼んだスレッドだけを `signal` で終わらせる。
    fn kill_thread(task: &mut Task<M::Cpu>, signal: Signal) -> Result<Step, End> {
        Self::leaving_call(task)?;
        Ok(Step::Left(Departure::Signaled(signal)))
    }

    /// 濾過を重ねて、戻す答えを返す。TSYNC なら、同じプロセスの他のスレッドもそろえる。
    ///
    /// # 契約
    /// - 後: 厳しい縛りなら EINVAL、重ねた命令が多すぎれば ENOMEM。そろえられないスレッドがあれば、その番号か ESRCH で、何も替えない。
    ///   他は 0 @test(seccomp_behaves_like_linux)
    pub(super) fn confine(&mut self, task: &mut Task<M::Cpu>, Confining { program, synchronize }: Confining) -> u64 {
        let before = task.own.confinement.clone();
        let mut after = before.clone();
        if let Err(refused) = after.attach(program) {
            return failure(match refused {
                Refused::Mode => Errno::Invalid,
                Refused::TooLong => Errno::NoMemory,
            });
        }
        if let Some(how) = synchronize {
            let process = task.process.number();
            let siblings = self.tasks.siblings(process);
            let apart = siblings.iter().find(|thread| self.tasks.sibling(process, **thread).is_some_and(|entry| !before.covers(&entry.strand.own.confinement)));
            if let Some(thread) = apart {
                return match how {
                    Unsynchronized::Thread => u64::from(*thread),
                    Unsynchronized::Missing => failure(Errno::NoProcess),
                };
            }
            for thread in siblings {
                if let Some(entry) = self.tasks.sibling_mut(process, thread) {
                    entry.strand.own.confinement = after.clone();
                    entry.strand.own.no_new_privileges |= task.own.no_new_privileges;
                }
            }
        }
        task.own.confinement = after;
        0
    }
}
