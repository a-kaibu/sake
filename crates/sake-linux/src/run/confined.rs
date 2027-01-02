//! seccomp の縛りを、呼び出しを始める前に当てる。

use sake_files::store::Store;
use sake_files::{Failure, Refusal};
use sake_linux_core::seccomp::{Action, Confinement, Data, Program, Refused};
use sake_linux_core::signals::Cause;
use sake_linux_core::ptrace::{Event, Happening, Phase, Stop};

use super::options::{Memories, Step};
use super::{Processes, failure};
use crate::calls::numbers::numbered;
use crate::calls::{Call, Confining, Request, Unsynchronized};
use crate::disk::Disk;
use crate::end::{End, Signal, state};
use crate::errno::Errno;
use crate::mman::Waits;
use crate::machine::{Machine, Return};
use crate::run::table::Task;
use crate::thread::Departure;

/// 呼び出しを始められるか。
pub(super) enum Admitted {
    /// 行う。中身は、待っていた呼び出しを続けるときの待った理由。
    Goes(Option<Waits>),
    /// 行わずに、次の一歩を進める。
    Stops(Step),
}

impl<M: Machine> Processes<M> {
    /// seccomp の縛りは、呼び出しを始めるときに一度だけ調べる (番号は restart_syscall に置き替える前のもの)。通知の答えを待っていれば、
    /// その続きで、そのまま行えと答えられたら、始めて行う呼び出し。
    pub(super) fn admitted<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, (request, resumed): (Request, Option<Waits>)) -> Result<Admitted, End> {
        if let Some(awaiting) = task.own.awaiting {
            return Ok(match self.awaited(memories, task, disk, awaiting, request)? {
                Some(step) => Admitted::Stops(step),
                None => Admitted::Goes(None),
            });
        }
        if resumed.is_none()
            && let Some(step) = self.confined(memories, task, disk, &request)?
        {
            return Ok(Admitted::Stops(step));
        }
        Ok(Admitted::Goes(resumed))
    }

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
    pub(super) fn confined<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, request: &Request) -> Result<Option<Step>, End> {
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
        let data = Data { number: request.number, architecture, pointer: request.counter, arguments: request.arguments };
        let (verdict, listener) = filters.answer(&data);
        let value = match verdict.action() {
            Action::Allow | Action::Log => return Ok(None),
            Action::Errno(errno) => 0u64.wrapping_sub(errno.into()),
            // (追う側の知らせの後の確かめ直し)
            Action::Trace(_) if after_trace => return Ok(None),
            Action::Trace(data) => match &mut task.own.trace {
                Some(tracee) if tracee.options().events.wants(Event::Seccomp) => {
                    tracee.advance(Phase::Filtered);
                    Self::debuggee(&mut task.placed.cpu)?.enter_call();
                    return Self::trace_stop(task, Stop::Happened(Happening::Seccomp(data.into()))).map(Some);
                }
                // (知らせを頼んだ追う側が居ない)
                Some(_) | None => failure(Errno::NoCall),
            },
            Action::Notify => match listener {
                Some(listener) if disk.files.listener_alive(listener) => return self.post_notice(task, disk, listener, data, *request).map(Some),
                // (見張るプロセスが居ない)
                Some(_) | None => failure(Errno::NoCall),
            },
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

    /// 濾過を重ねて、戻す答えを返す。TSYNC なら、同じプロセスの他のスレッドもそろえる。通知の記述子を頼めば、その記述子を返す。
    ///
    /// # 契約
    /// - 後: 記述子が空いていなければ EMFILE、厳しい縛りなら EINVAL、通知の記述子を持つ濾過に重ねれば EBUSY、重ねた命令が多すぎれば ENOMEM。
    ///   そろえられないスレッドがあれば、その番号か ESRCH で、何も替えない。他は 0 か通知の記述子 @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる self, disk — 記述子を開いた後で断る
    pub(super) fn confine<S: Store>(&mut self, task: &mut Task<M::Cpu>, disk: &mut Disk<S>, Confining { program, synchronize, listen }: Confining) -> Result<u64, End> {
        let Some(killable) = listen else {
            return Ok(match self.stack_filter(task, program, None, synchronize) {
                Ok(()) => 0,
                Err(refused) => refused,
            });
        };
        let listener = self.listeners.open(killable);
        let fd = match disk.files.listener_open(listener) {
            Ok(fd) => fd,
            Err(Failure::Refused(Refusal::TooManyOpen)) => {
                self.listeners.close(listener);
                return Ok(failure(Errno::TooManyOpen));
            }
            Err(_) => return Err(state("通知の記述子を開けない")),
        };
        Ok(match self.stack_filter(task, program, Some(listener), synchronize) {
            Ok(()) => u64::from(fd.cast_unsigned()),
            Err(refused) => {
                disk.files.close(fd).map_err(|_| state("通知の記述子を閉じられない"))?;
                self.listeners.close(listener);
                refused
            }
        })
    }

    /// 呼んだスレッドの濾過に `program` を重ねる。断れば戻す答え。
    fn stack_filter(&mut self, task: &mut Task<M::Cpu>, program: Program, listener: Option<u64>, synchronize: Option<Unsynchronized>) -> Result<(), u64> {
        let before = task.own.confinement.clone();
        let mut after = before.clone();
        if listener.is_some() && matches!(&before, Confinement::Filtered(filters) if filters.listens()) {
            return Err(failure(Errno::Busy));
        }
        after.attach(program, listener).map_err(|refused| {
            failure(match refused {
                Refused::Mode => Errno::Invalid,
                Refused::TooLong => Errno::NoMemory,
            })
        })?;
        if let Some(how) = synchronize {
            let process = task.process.number();
            let siblings = self.tasks.siblings(process);
            let apart = siblings.iter().find(|thread| self.tasks.sibling(process, **thread).is_some_and(|entry| !before.covers(&entry.strand.own.confinement)));
            if let Some(thread) = apart {
                return Err(match how {
                    Unsynchronized::Thread => u64::from(*thread),
                    Unsynchronized::Missing => failure(Errno::NoProcess),
                });
            }
            for thread in siblings {
                if let Some(entry) = self.tasks.sibling_mut(process, thread) {
                    entry.strand.own.confinement = after.clone();
                    entry.strand.own.no_new_privileges |= task.own.no_new_privileges;
                }
            }
        }
        task.own.confinement = after;
        Ok(())
    }
}
