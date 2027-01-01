//! PTRACE_GETREGSET・PTRACE_SETREGSET・PTRACE_GET_SYSCALL_INFO。

use sake_linux_core::ptrace::{register_set, described, Called, Place, Range, Regset, Stop};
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
    base: u64,
    /// 写すバイト数。
    length: usize,
}

impl<M: Machine> Processes<M> {
    /// `asking.data` の `struct iovec` を読み、組の番号 `asking.address` で写す範囲を決め、長さを書き戻す。
    fn vector(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Result<Result<Vector, Refusal>, crate::end::End> {
        let word = M::ABI.word();
        let mut text = vec![0; word.saturating_mul(2)];
        if !M::ABI.reaches(asking.data, len64(text.len())) || memories.of(task.placed.process)?.copy_in(asking.data, &mut text)? < text.len() {
            return Ok(Err(Errno::BadAddress.into()));
        }
        let Some((base, length)) = text.split_at_checked(word) else { return Err(crate::end::state("iovec の長さ")) };
        let [base, length] = [base, length].map(|bytes| {
            let mut wide = [0; 8];
            for (to, from) in wide.iter_mut().zip(bytes) {
                *to = *from;
            }
            u64::from_le_bytes(wide)
        });
        let size = self.cpu_of(asking.thread)?.registers().len();
        let length = match register_set(Range { kind: asking.address, length }, size) {
            Ok((Regset::General, length)) => length,
            Ok((Regset::Unmeasured, _)) => return Ok(Err(Refusal::Case(Case::Trace))),
            Err(errno) => return Ok(Err(errno.into())),
        };
        Ok(Ok(Vector { base, length }))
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
        let registers = self.cpu_of(asking.thread)?.registers();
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
        let mut registers = self.cpu_of(asking.thread)?.registers();
        let Some(part) = registers.get_mut(..vector.length) else { return Err(crate::end::state("レジスタの組の長さ")) };
        if !M::ABI.reaches(vector.base, len64(vector.length)) || memories.of(task.placed.process)?.copy_in(vector.base, part)? < vector.length {
            return Ok(Err(Errno::BadAddress.into()));
        }
        if !self.cpu_of(asking.thread)?.set_registers(&registers) {
            return Ok(Err(Errno::Io.into()));
        }
        Self::copied(memories, task, asking, vector)
    }

    /// PTRACE_GET_SYSCALL_INFO。`asking.address` は受け取る長さで、答えは全体の長さ。
    pub(super) fn call_information(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        let marked = asking.tracee.options().marks_calls;
        let debuggee = self.cpu_of(asking.thread)?;
        let called = match asking.stop {
            Stop::Entry if marked => Called::Entry { number: debuggee.number(), arguments: debuggee.arguments() },
            Stop::Exit if marked => Called::Exit { value: debuggee.result() },
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => Called::None,
        };
        let bytes = described(Place { architecture: debuggee.architecture(), instruction: debuggee.pointer(), stack: debuggee.stack() }, called);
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
