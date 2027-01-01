//! 追われて止まっているスレッドの、止めるシグナルの並びと残っているシグナル。

use sake_linux_core::signals::Queue;
use sake_linux_core::userns::Ids;
use sake_mem::guest::len64;

use crate::end::state;
use crate::errno::Errno;
use crate::machine::Machine;
use super::super::super::options::Memories;
use super::super::super::table::Task;
use super::super::super::Processes;
use super::{Answer, Asking};

/// `sigset_t` のバイト数。
const SET: usize = 8;
/// `siginfo` の大きさ。
const INFORMATION: usize = 128;
/// `struct ptrace_peeksiginfo_args` のバイト数。
const ARGUMENTS: usize = 16;
/// PTRACE_PEEKSIGINFO_SHARED。
const SHARED: u32 = 1;

impl<M: Machine> Processes<M> {
    /// PTRACE_GETSIGMASK。呼び出しの間だけ替えた並びは、前の並びを答える。
    pub(super) fn get_mask(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        if asking.address != len64(SET) {
            return Ok(Err(Errno::Invalid.into()));
        }
        let Some((_, entry)) = self.tasks.thread(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        let mask = entry.strand.signals.mask().to_le_bytes();
        Self::put(memories, task, asking.data, &mask)
    }

    /// PTRACE_SETSIGMASK。
    pub(super) fn set_mask(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking) -> Answer {
        if asking.address != len64(SET) {
            return Ok(Err(Errno::Invalid.into()));
        }
        let mut set = [0; SET];
        if let Err(errno) = Self::take(memories, task, asking.data, &mut set)? {
            return Ok(Err(errno.into()));
        }
        let Some(held) = self.tasks.thread_mut(asking.thread) else { return Err(state("追われているスレッドが無い")) };
        held.entry.strand.signals.set_mask(u64::from_le_bytes(set));
        Ok(Ok(0))
    }

    /// PTRACE_PEEKSIGINFO。列の位置 `off` から `nr` 個までの `siginfo` を写し、写した数を答える。
    pub(super) fn peek_information(&mut self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, asking: Asking, users: Ids) -> Answer {
        let mut arguments = [0; ARGUMENTS];
        if let Err(errno) = Self::take(memories, task, asking.address, &mut arguments)? {
            return Ok(Err(errno.into()));
        }
        let [o0, o1, o2, o3, o4, o5, o6, o7, f0, f1, f2, f3, n0, n1, n2, n3] = arguments;
        let first = u64::from_le_bytes([o0, o1, o2, o3, o4, o5, o6, o7]);
        let flags = u32::from_le_bytes([f0, f1, f2, f3]);
        let Ok(count) = u32::try_from(i32::from_le_bytes([n0, n1, n2, n3])) else { return Ok(Err(Errno::Invalid.into())) };
        if flags & !SHARED != 0 {
            return Ok(Err(Errno::Invalid.into()));
        }
        let queue = if flags == SHARED { Queue::Process } else { Queue::Thread };
        let mut copied: u64 = 0;
        while copied < u64::from(count) {
            let Some(at) = first.checked_add(copied).and_then(|at| usize::try_from(at).ok()) else { break };
            let Some((held, entry)) = self.tasks.thread(asking.thread) else { return Err(state("追われているスレッドが無い")) };
            let Some((signal, cause)) = entry.strand.signals.waiting(&held.handlers, queue, at) else { break };
            let mut bytes = self.cpu_of(asking.thread)?.information(u32::from(signal.number()), cause, users);
            bytes.resize(INFORMATION, 0);
            let place = asking.data.saturating_add(copied.saturating_mul(len64(INFORMATION)));
            if let Err(refusal) = Self::put(memories, task, place, &bytes)? {
                return Ok(if copied == 0 { Err(refusal) } else { Ok(copied) });
            }
            copied = copied.saturating_add(1);
        }
        Ok(Ok(copied))
    }
}
