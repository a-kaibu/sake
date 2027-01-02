//! PTRACE_GETREGSET・PTRACE_SETREGSET・PTRACE_GET_SYSCALL_INFO。

use sake_linux_core::ptrace::{register_set, described, Called, Layout, Place, Range, Regset, Stop};
use sake_mem::guest::len64;

use crate::end::Case;
use crate::errno::Errno;
use crate::machine::Machine;
use super::super::super::options::Memories;
use super::super::super::table::Task;
use super::super::super::Processes;
use super::{Answer, Asking, Refusal};

/// 呼んだスレッドのメモリの `struct iovec`。
#[derive(Clone, Copy)]
struct Vector {
    set: Regset,
    base: u64,
    /// 写すバイト数。
    length: usize,
}

impl<M: Machine> Processes<M> {
    /// `asking.data` の `struct iovec` を読み、組の番号 `asking.address` で写す範囲を決め、長さを書き戻す。
    fn vector(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Result<Result<Vector, Refusal>, crate::end::End> {
        let word = M::ABI.word();
        let mut text = vec![0; word.saturating_mul(2)];
        if let Err(errno) = Self::take(memories, task, asking.data, &mut text)? {
            return Ok(Err(errno.into()));
        }
        let Some((base, length)) = text.split_at_checked(word) else { return Err(crate::end::state("iovec の長さ")) };
        let [base, length] = [base, length].map(|bytes| {
            let mut wide = [0; 8];
            for (to, from) in wide.iter_mut().zip(bytes) {
                *to = *from;
            }
            u64::from_le_bytes(wide)
        });
        let debuggee = self.cpu_of(asking.thread)?;
        let (layout, size) = (debuggee.layout(), debuggee.registers().len());
        let (set, length) = match register_set(layout, Range { kind: asking.address, length }, size) {
            Ok((Regset::Unmeasured, _)) => return Ok(Err(Refusal::Case(Case::Trace))),
            Ok(wanted) => wanted,
            Err(errno) => return Ok(Err(errno.into())),
        };
        Ok(Ok(Vector { set, base, length }))
    }

    /// 写し終えたので、`struct iovec` の長さの欄を書く。
    fn copied(memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking, vector: Vector) -> Answer {
        let bytes = M::ABI.encode(&[len64(vector.length)]);
        Self::put(memories, task, asking.data.saturating_add(len64(M::ABI.word())), &bytes)
    }

    /// PTRACE_GETREGSET。
    pub(super) fn get_register_set(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let vector = match self.vector(memories, task, asking)? {
            Ok(vector) => vector,
            Err(refused) => return Ok(Err(refused)),
        };
        let registers = self.image(asking.thread, vector.set)?;
        let Some(part) = registers.get(..vector.length) else { return Err(crate::end::state("レジスタの組の長さ")) };
        if let Err(refused) = Self::put(memories, task, vector.base, part)? {
            return Ok(Err(refused));
        }
        Self::copied(memories, task, asking, vector)
    }

    /// PTRACE_SETREGSET。短い長さは、先頭のレジスタだけを替える。
    pub(super) fn set_register_set(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let vector = match self.vector(memories, task, asking)? {
            Ok(vector) => vector,
            Err(refused) => return Ok(Err(refused)),
        };
        // (ハードウェアの組は、渡された長さの分だけを順に置く)
        let mut registers = match vector.set {
            Regset::Breakpoints | Regset::Watchpoints => vec![0; vector.length],
            Regset::General | Regset::Float | Regset::Extended | Regset::ThreadLocal | Regset::CallNumber | Regset::Unmeasured => self.image(asking.thread, vector.set)?,
        };
        // (x86 の x87 と SSE の組は、全体を替える。Arm64 の組は先頭だけを替えられる)
        if self.cpu_of(asking.thread)?.layout() != Layout::Arm64 && vector.set != Regset::General && vector.length < registers.len() {
            return Ok(Err(Errno::Invalid.into()));
        }
        let Some(part) = registers.get_mut(..vector.length) else { return Err(crate::end::state("レジスタの組の長さ")) };
        if let Err(errno) = Self::take(memories, task, vector.base, part)? {
            return Ok(Err(errno.into()));
        }
        if let Err(errno) = self.place_image(asking.thread, vector.set, &registers)? {
            return Ok(Err(errno.into()));
        }
        Self::copied(memories, task, asking, vector)
    }

    /// 組 `set` のいまの像。
    fn image(&mut self, thread: u32, set: Regset) -> Result<Vec<u8>, crate::end::End> {
        let debuggee = self.cpu_of(thread)?;
        if set == Regset::General {
            return Ok(debuggee.registers());
        }
        debuggee.image(set).ok_or(crate::end::state("この CPU に無い組を読む"))
    }

    /// 組 `set` を像 `bytes` にする。置けない値はその失敗。
    fn place_image(&mut self, thread: u32, set: Regset, bytes: &[u8]) -> Result<Result<(), Errno>, crate::end::End> {
        let debuggee = self.cpu_of(thread)?;
        if set == Regset::General {
            return Ok(debuggee.set_registers(bytes));
        }
        debuggee.set_image(set, bytes).ok_or(crate::end::state("この CPU に無い組を書く"))
    }

    /// PTRACE_GETFPREGS と PTRACE_GETFPXREGS。
    pub(super) fn get_floats(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking, set: Regset) -> Answer {
        let bytes = self.image(asking.thread, set)?;
        Self::put(memories, task, asking.data, &bytes)
    }

    /// PTRACE_SETFPREGS と PTRACE_SETFPXREGS。
    pub(super) fn set_floats(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking, set: Regset) -> Answer {
        let mut bytes = self.image(asking.thread, set)?;
        if let Err(errno) = Self::take(memories, task, asking.data, &mut bytes)? {
            return Ok(Err(errno.into()));
        }
        Ok(match self.place_image(asking.thread, set, &bytes)? {
            Ok(()) => Ok(0),
            Err(errno) => Err(errno.into()),
        })
    }

    /// PTRACE_GET_SYSCALL_INFO。`asking.address` は受け取る長さで、答えは全体の長さ。
    pub(super) fn call_information(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let marked = asking.tracee.options().marks_calls;
        let debuggee = self.cpu_of(asking.thread)?;
        let called = match asking.stop {
            Stop::Entry if marked => Called::Entry { number: debuggee.number(), arguments: debuggee.arguments() },
            Stop::Exit if marked => Called::Exit { value: debuggee.result() },
            // (seccomp の知らせは、印を頼んでいなくても様子を答える)
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => match asking.stop.filtered() {
                Some(data) => Called::Seccomp { number: debuggee.number(), arguments: debuggee.arguments(), data },
                None => Called::None,
            },
        };
        let bytes = described(Place { architecture: debuggee.layout().architecture(), instruction: debuggee.pointer(), stack: debuggee.stack() }, called);
        let room = match usize::try_from(asking.address) {
            Ok(room) => room.min(bytes.len()),
            Err(std::num::TryFromIntError { .. }) => bytes.len(),
        };
        let Some(part) = bytes.get(..room) else { return Err(crate::end::state("呼び出しの様子の長さ")) };
        Ok(match Self::put(memories, task, asking.data, part)? {
            Ok(_) => Ok(len64(bytes.len())),
            Err(refused) => Err(refused),
        })
    }
}
