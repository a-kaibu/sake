//! `ptrace` の頼みを行う。

use kome::ProcessId;
use sake_linux_core::ptrace::{Asked, Mode, Options, Origin, Request, Stop, Tracee};
use sake_linux_core::schedule;
use sake_mem::guest::len64;

use crate::calls::Tracing;
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::machine::{Machine, UserField};
use crate::signals::{Cause, Queue};
use super::super::options::Memories;
use super::super::table::{self, Run, Task};
use super::super::{Processes, failure, unsendable};
use super::release;

/// `siginfo_t` のバイト数。
const INFORMATION: usize = 128;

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
        let user = task.own.user();
        let Some(table::Held { state: held, entry }) = self.tasks.thread_mut(thread) else { return Ok(Ok(failure(Errno::NoProcess))) };
        let Some(tracee) = entry.strand.own.trace.filter(|tracee| tracee.tracer() == caller) else { return Ok(Ok(failure(Errno::NoProcess))) };
        if wanted == Some(Request::Kill) {
            schedule::post(&mut held.handlers, &mut entry.strand.signals, false, Signal::KILL, Cause::Sent { process: caller, user }, Queue::Process).map_err(unsendable).map_err(|_| state("SIGKILL を送れない"))?;
            return Ok(Ok(0));
        }
        let Some(stop) = tracee.stopped() else { return Ok(Ok(failure(Errno::NoProcess))) };
        let Some(wanted) = wanted else { return Ok(Err(Case::Trace)) };
        let word = M::ABI.word();
        let space = entry.strand.placed.process;
        let answer: Result<u64, Errno> = match wanted {
            Request::TraceMe | Request::Kill => return Err(state("先に扱う頼み")),
            Request::Continue | Request::Calls | Request::Step | Request::Detach => {
                let mode = match wanted {
                    Request::Calls => Mode::Calls,
                    Request::Step => Mode::Step,
                    Request::TraceMe | Request::Peek | Request::PeekUser | Request::Poke | Request::PokeUser | Request::Continue | Request::Kill | Request::Registers | Request::SetRegisters | Request::Detach | Request::SetOptions | Request::EventMessage | Request::Information => Mode::Run,
                };
                let mut moving = tracee;
                match moving.resume(mode, data, Cause::Sent { process: caller, user }) {
                    Ok(onward) => {
                        entry.strand.own.onward = Some(onward);
                        let code = if mode == Mode::Step { Some(Self::upcoming(memories, space, Self::debuggee(&mut entry.strand.placed.cpu)?.pointer())?) } else { None };
                        Self::debuggee(&mut entry.strand.placed.cpu)?.step(code.as_deref());
                        entry.strand.own.trace = Some(moving);
                        if wanted == Request::Detach {
                            release(&mut entry.strand, Some(stop));
                        }
                        entry.run = Run::Ready;
                        Ok(0)
                    }
                    Err(errno) => Err(errno),
                }
            }
            Request::Peek => {
                let mut bytes = vec![0; word];
                if memories.of(space)?.peek(address, &mut bytes)? {
                    Self::put(memories, task, data, &bytes)?
                } else {
                    Err(Errno::Io)
                }
            }
            Request::Poke => {
                let bytes = M::ABI.encode(&[data]);
                if memories.of(space)?.poke(address, &bytes)? { Ok(0) } else { Err(Errno::Io) }
            }
            Request::Registers => {
                let bytes = Self::debuggee(&mut entry.strand.placed.cpu)?.registers();
                Self::put(memories, task, data, &bytes)?
            }
            Request::SetRegisters => {
                let debuggee = Self::debuggee(&mut entry.strand.placed.cpu)?;
                let mut bytes = debuggee.registers();
                if memories.of(task.placed.process)?.copy_in(data, &mut bytes)? < bytes.len() {
                    Err(Errno::BadAddress)
                } else if debuggee.set_registers(&bytes) {
                    Ok(0)
                } else {
                    Err(Errno::Io)
                }
            }
            Request::PeekUser => {
                let debuggee = Self::debuggee(&mut entry.strand.placed.cpu)?;
                match debuggee.user_field(address) {
                    field if field != UserField::Outside && address.is_multiple_of(len64(word)) => {
                        let mut bytes = vec![0; word];
                        if field == UserField::Register
                            && let Some(held) = usize::try_from(address).ok().and_then(|at| debuggee.registers().get(at..)?.get(..word).map(<[u8]>::to_vec))
                        {
                            bytes = held;
                        }
                        Self::put(memories, task, data, &bytes)?
                    }
                    UserField::Register | UserField::Unused | UserField::Debug | UserField::Outside => Err(Errno::Io),
                }
            }
            Request::PokeUser => {
                let debuggee = Self::debuggee(&mut entry.strand.placed.cpu)?;
                match debuggee.user_field(address) {
                    _ if !address.is_multiple_of(len64(word)) => Err(Errno::Io),
                    UserField::Register => {
                        let mut registers = debuggee.registers();
                        let bytes = M::ABI.encode(&[data]);
                        let Some(held) = usize::try_from(address).ok().and_then(|at| registers.get_mut(at..)?.get_mut(..bytes.len())) else { return Err(state("レジスタの位置")) };
                        held.copy_from_slice(&bytes);
                        if debuggee.set_registers(&registers) { Ok(0) } else { Err(Errno::Io) }
                    }
                    UserField::Unused => Ok(0),
                    UserField::Debug if data == 0 => Ok(0),
                    // (ハードウェアのブレークポイントは置けない)
                    UserField::Debug => return Ok(Err(Case::Trace)),
                    UserField::Outside => Err(Errno::Io),
                }
            }
            Request::SetOptions => match Options::parsed(data) {
                Ok(Asked::Options(options)) => {
                    let mut changed = tracee;
                    changed.set_options(options);
                    entry.strand.own.trace = Some(changed);
                    Ok(0)
                }
                Ok(Asked::Unmeasured) => return Ok(Err(Case::Trace)),
                Err(errno) => Err(errno),
            },
            Request::EventMessage => {
                let bytes = M::ABI.encode(&[stop.message()]);
                Self::put(memories, task, data, &bytes)?
            }
            Request::Information => {
                let marked = tracee.options().marks_calls;
                let told = match stop {
                    Stop::Entry | Stop::Exit => Some((u32::from(Signal::TRAP.number()), Cause::Trapped { code: stop.number(marked), process: thread, user: entry.strand.own.user() })),
                    Stop::Signal(signal, origin) => Some((u32::from(signal.number()), Origin::cause(origin))),
                    Stop::Group(_) => None,
                };
                match told {
                    Some((number, cause)) => {
                        let mut bytes = Self::debuggee(&mut entry.strand.placed.cpu)?.information(number, cause);
                        bytes.resize(INFORMATION, 0);
                        Self::put(memories, task, data, &bytes)?
                    }
                    None => Err(Errno::Invalid),
                }
            }
        };
        Ok(Ok(match answer {
            Ok(value) => value,
            Err(errno) => failure(errno),
        }))
    }

    /// 空間 `space` の `at` にある次の命令のバイト (読める所まで、命令の最も長い 15 バイト)。
    fn upcoming(memories: &mut Memories<'_, M::Region>, space: ProcessId, at: u64) -> Result<Vec<u8>, End> {
        let mut memory = memories.of(space)?;
        let mut code = Vec::new();
        for address in (at..).take(15) {
            let mut byte = [0];
            if !memory.peek(address, &mut byte)? {
                break;
            }
            code.extend(byte);
        }
        Ok(code)
    }

    /// 呼んだスレッドの `at` に `bytes` を書く。書けなければ EFAULT。
    fn put(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, at: u64, bytes: &[u8]) -> Result<Result<u64, Errno>, End> {
        let mut memory = memories.of(task.placed.process)?;
        Ok(if M::ABI.reaches(at, len64(bytes.len())) && memory.copy_out(at, bytes)? == bytes.len() { Ok(0) } else { Err(Errno::BadAddress) })
    }

    /// PTRACE_TRACEME。
    fn trace_me(&self, task: &mut Task<M::Cpu>) -> Result<u64, Case> {
        if task.own.trace.is_some() {
            return Ok(failure(Errno::NotPermitted));
        }
        let parent = task.process.member().parent;
        // (長でないスレッドを追うのは扱わない)
        if task.thread != task.process.number() {
            return Err(Case::Trace);
        }
        // (実行の外の親は、追えない)
        if self.tasks.get(parent).is_none() {
            return Err(Case::OtherProcess);
        }
        task.own.trace = Some(Tracee::new(parent));
        task.signals.trace(true);
        Ok(0)
    }
}
