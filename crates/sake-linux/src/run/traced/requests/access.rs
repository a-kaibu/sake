//! 追われて止まっているスレッドのメモリとレジスタと `siginfo` を読み書きする。

use sake_linux_core::ptrace::hardware::Poke;
use sake_linux_core::userns::Ids;
use sake_linux_core::ptrace::{Origin, Rewritten, Stop};
use sake_mem::guest::len64;

use crate::end::{End, Signal, state};
use crate::errno::Errno;
use crate::machine::{Debuggee, Machine, UserField};
use crate::signals::Cause;
use super::super::super::options::Memories;
use super::super::super::table::Task;
use super::super::super::Processes;
use super::{Answer, Asking};

/// `siginfo_t` のバイト数。
const INFORMATION: usize = 128;
/// PTRACE_EVENT_STOP の `si_code` の上の 8 ビット。
const EVENT_STOP: u32 = 128 << 8;
/// 命令の最も長いバイト数。
const LONGEST_INSTRUCTION: usize = 15;

impl<M: Machine> Processes<M> {
    /// 追われているスレッド `thread` の CPU。
    pub(super) fn cpu_of(&mut self, thread: u32) -> Result<&mut dyn Debuggee, End> {
        let Some(held) = self.tasks.thread_mut(thread) else { return Err(state("追われているスレッドが無い")) };
        Self::debuggee(&mut held.entry.strand.placed.cpu)
    }

    /// 追われているスレッド `thread` の空間の番号。
    fn space_of(&self, thread: u32) -> Result<kome::ProcessId, End> {
        let Some((_, entry)) = self.tasks.thread(thread) else { return Err(state("追われているスレッドが無い")) };
        Ok(entry.strand.placed.process)
    }

    /// スレッド `thread` の次の命令のバイト (読める所まで)。
    pub(super) fn upcoming(&mut self, memories: &mut Memories<'_, M::Region>, thread: u32) -> Result<Vec<u8>, End> {
        let at = self.cpu_of(thread)?.pointer();
        let mut memory = memories.of(self.space_of(thread)?)?;
        let mut code = Vec::new();
        for address in (at..).take(LONGEST_INSTRUCTION) {
            let mut byte = [0];
            if !memory.peek(address, &mut byte)? {
                break;
            }
            code.extend(byte);
        }
        Ok(code)
    }

    /// PTRACE_PEEKDATA。
    pub(super) fn peek_word(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let mut bytes = vec![0; M::ABI.word()];
        if !memories.of(self.space_of(asking.thread)?)?.peek(asking.address, &mut bytes)? {
            return Ok(Err(Errno::Io.into()));
        }
        Self::put(memories, task, asking.data, &bytes)
    }

    /// PTRACE_POKEDATA。
    pub(super) fn poke_word(&self, memories: &mut Memories<'_, M::Region>, asking: Asking) -> Answer {
        let bytes = M::ABI.encode(&[asking.data]);
        let wrote = memories.of(self.space_of(asking.thread)?)?.poke(asking.address, &bytes)?;
        Ok(if wrote { Ok(0) } else { Err(Errno::Io.into()) })
    }

    /// PTRACE_GETREGS。
    pub(super) fn get_registers(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let bytes = self.cpu_of(asking.thread)?.registers();
        Self::put(memories, task, asking.data, &bytes)
    }

    /// PTRACE_SETREGS。
    pub(super) fn set_registers(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let mut bytes = self.cpu_of(asking.thread)?.registers();
        if let Err(errno) = Self::take(memories, task, asking.data, &mut bytes)? {
            return Ok(Err(errno.into()));
        }
        Ok(match self.cpu_of(asking.thread)?.set_registers(&bytes) {
            Ok(()) => Ok(0),
            Err(errno) => Err(errno.into()),
        })
    }

    /// `struct user` の位置 `address` の欄。語の境でないか欄の外なら EIO。
    fn field(&mut self, asking: Asking) -> Result<Result<UserField, Errno>, End> {
        let word = len64(M::ABI.word());
        let field = self.cpu_of(asking.thread)?.user_field(asking.address);
        Ok(if !asking.address.is_multiple_of(word) || field == UserField::Outside { Err(Errno::Io) } else { Ok(field) })
    }

    /// PTRACE_PEEKUSER。
    pub(super) fn peek_user(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let field = match self.field(asking)? {
            Ok(field) => field,
            Err(errno) => return Ok(Err(errno.into())),
        };
        let word = M::ABI.word();
        let mut bytes = vec![0; word];
        // (レジスタより後ろの欄は、何も使っていなければ 0)
        if field == UserField::Debug {
            let debuggee = self.cpu_of(asking.thread)?;
            let index = debuggee.layout().debug_register(asking.address).ok_or(state("デバッグレジスタの位置"))?;
            let held = debuggee.hardware().ok_or(state("デバッグレジスタの無い CPU"))?.read(index);
            bytes.copy_from_slice(M::ABI.encode(&[held]).as_slice());
        }
        if field == UserField::Register {
            let registers = self.cpu_of(asking.thread)?.registers();
            let Some(held) = usize::try_from(asking.address).ok().and_then(|at| registers.get(at..)?.get(..word)) else { return Err(state("レジスタの位置")) };
            bytes.copy_from_slice(held);
        }
        Self::put(memories, task, asking.data, &bytes)
    }

    /// PTRACE_POKEUSER。
    pub(super) fn poke_user(&mut self, asking: Asking) -> Answer {
        let field = match self.field(asking)? {
            Ok(field) => field,
            Err(errno) => return Ok(Err(errno.into())),
        };
        if field == UserField::Debug {
            let debuggee = self.cpu_of(asking.thread)?;
            let layout = debuggee.layout();
            let index = layout.debug_register(asking.address).ok_or(state("デバッグレジスタの位置"))?;
            let hardware = debuggee.hardware().ok_or(state("デバッグレジスタの無い CPU"))?;
            return Ok(match hardware.write(Poke { index, value: asking.data }, layout.breakpoint_limit()) {
                Ok(()) => Ok(0),
                Err(errno) => Err(errno.into()),
            });
        }
        if field == UserField::ReadOnly {
            return Ok(Err(Errno::Io.into()));
        }
        if field != UserField::Register {
            return Ok(Ok(0));
        }
        let bytes = M::ABI.encode(&[asking.data]);
        let debuggee = self.cpu_of(asking.thread)?;
        let mut registers = debuggee.registers();
        let Some(held) = usize::try_from(asking.address).ok().and_then(|at| registers.get_mut(at..)?.get_mut(..bytes.len())) else { return Err(state("レジスタの位置")) };
        held.copy_from_slice(&bytes);
        Ok(match debuggee.set_registers(&registers) {
            Ok(()) => Ok(0),
            Err(errno) => Err(errno.into()),
        })
    }

    /// PTRACE_GETSIGINFO。
    pub(super) fn information_of(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking, users: Ids) -> Answer {
        let Some((held, entry)) = self.tasks.thread(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        let user = held.identity(&entry.strand.own).user;
        // (止まったスレッドの番号は、そのスレッドの名前空間のもの)
        let own = self.pids.view(asking.thread).shown(asking.thread);
        // (書き換えた siginfo は、番号もその中にある)
        let (number, cause) = match (asking.tracee.written(), asking.stop) {
            (Some(info), _) => (info.signo(), Cause::Rewritten { info, instruction: false }),
            (None, Stop::Entry | Stop::Exit) => (u32::from(Signal::TRAP.number()), Cause::Trapped { code: asking.stop.number(asking.tracee.options().marks_calls), process: own, user }),
            (None, Stop::Signal(signal, origin)) => (u32::from(signal.number()), Origin::cause(origin)),
            // (出来事の番号は、番号の上の 8 ビットに置く)
            (None, Stop::Group(_)) => return Ok(Err(Errno::Invalid.into())),
            (None, Stop::Event(signal)) => (u32::from(signal.number()), Cause::Trapped { code: u32::from(signal.number()) | EVENT_STOP, process: own, user }),
            (None, Stop::Happened(happening)) => (u32::from(Signal::TRAP.number()), Cause::Trapped { code: u32::from(Signal::TRAP.number()) | happening.event().number() << 8, process: own, user }),
        };
        let mut bytes = self.cpu_of(asking.thread)?.information(number, cause, users);
        bytes.resize(INFORMATION, 0);
        Self::put(memories, task, asking.data, &bytes)
    }

    /// PTRACE_SETSIGINFO。
    pub(super) fn set_information(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let layout = self.cpu_of(asking.thread)?.layout();
        let mut image = vec![0; Rewritten::length(layout)];
        if let Err(errno) = Self::take(memories, task, asking.data, &mut image)? {
            return Ok(Err(errno.into()));
        }
        let info = Rewritten::read(layout, &image);
        if info.checks_the_rest(layout) {
            let mut rest = vec![0; INFORMATION.saturating_sub(image.len())];
            if let Err(errno) = Self::take(memories, task, asking.data.saturating_add(len64(image.len())), &mut rest)? {
                return Ok(Err(errno.into()));
            }
            if rest.iter().any(|byte| *byte != 0) {
                return Ok(Err(Errno::ArgumentsTooLong.into()));
            }
        }
        let mut tracee = asking.tracee;
        if let Err(errno) = tracee.rewrite(info) {
            return Ok(Err(errno.into()));
        }
        let Some(held) = self.tasks.thread_mut(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        held.entry.strand.own.trace = Some(tracee);
        Ok(Ok(0))
    }
}
