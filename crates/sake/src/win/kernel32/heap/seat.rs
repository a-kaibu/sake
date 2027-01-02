//! ヒープと Global・Local の関数の入口 ([`sake_kernel32_core::memory::heaps::entry`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::memory::heaps::Target;
use sake_kernel32_core::memory::heaps::entry::{ArenaOp, HeapSeat};
use sake_kernel32_core::memory::heaps::information::Informing;
use sake_kernel32_core::memory::heaps::global::entry::{BlockOp, BlockSeat};
use sake_kernel32_core::memory::moveable::Family;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::step::stopped;

/// 呼び出しの文脈を、ヒープの関数の触る所にする。
pub fn heap_seat<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn HeapSeat {
    ctx
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

impl HeapSeat for Ctx<'_, '_, Kernel32> {
    fn arena(&mut self, target: Target, op: ArenaOp) -> Result<Answer, Halt> {
        let word = super::needs::word(self);
        let (win, env) = self.whole();
        win.arena_step(env, word, |arena| arena.perform(target, op))
    }

    fn enter(&mut self, heap: u32) -> Result<(), Halt> {
        let thread = self.thread();
        self.dll_mut().heap_locks.entry(heap).or_default().enter(thread).ok_or(Halt::Broken(sake_core::end::Broken::State("ヒープの錠の深さがあふれた")))
    }

    fn leave(&mut self, heap: u32) -> Result<(), Halt> {
        let thread = self.thread();
        let process = self.process();
        let (kernel32, _, env) = self.parts();
        let lock = kernel32.heap_locks.get_mut(&heap).ok_or(refused(Kernel32Case::HeapUnlockWithoutLock))?;
        lock.leave(thread).ok_or(refused(Kernel32Case::HeapUnlockWithoutLock))?;
        lock.pass(env, process).map_err(stopped)
    }

    fn forget(&mut self, heap: u32) -> Result<(), Halt> {
        let thread = self.thread();
        if self.dll().heap_locks.get(&heap).is_some_and(|lock| lock.held_by_other(thread) || lock.awaited()) {
            return Err(refused(Kernel32Case::HeapLockedByOther));
        }
        self.dll_mut().heap_locks.remove(&heap);
        Ok(())
    }
}

/// 呼び出しの文脈を、ヒープの情報の関数の触る所にする。
pub fn informing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Informing {
    ctx
}

impl Informing for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}

/// 呼び出しの文脈を、Global と Local の関数の触る所にする。
pub fn block_seat<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn BlockSeat {
    ctx
}

impl BlockSeat for Ctx<'_, '_, Kernel32> {
    fn blocks(&mut self, family: Family, op: BlockOp) -> Result<Answer, Halt> {
        let word = super::needs::word(self);
        let (win, env) = self.whole();
        win.blocks_step(env, word, |blocks| blocks.perform(family, op))
    }
}
