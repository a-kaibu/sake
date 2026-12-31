//! 呼び出しの文脈は、処理の関数のメモリとヒープの口 ([`Blocks`]) である。

use sake_kernel32_core::memory::heaps::Which;
use sake_winapi::alloc::{Blocks, Collated, Dated};
use sake_winapi::error::WinError;
use sake_winapi::guest::Memory;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::stopped;
use crate::guest::Va;
use crate::win::ctx::{Ctx, DllState};

const API: &str = "DLL のヒープ";

impl<D: DllState> Memory for Ctx<'_, '_, D> {
    fn load(&mut self, process: kome::ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        self.whole().1.load(process, at, into)
    }

    fn store(&mut self, process: kome::ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.whole().1.store(process, at, bytes)
    }

    fn writable(&mut self, process: kome::ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.whole().1.writable(process, at, len)
    }
}

impl<D: DllState> Blocks for Ctx<'_, '_, D> {
    fn process(&self) -> kome::ProcessId {
        Ctx::process(self)
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        let word = if self.view().is_wide() { Word::Wide } else { Word::Narrow };
        let (win, env) = self.whole();
        win.with_arena(env, API, word, |arena| arena.alloc(Which::Process, size, zeroed)).map_err(stopped)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        Ok(self.whole().0.free_process_block(start))
    }

    fn size(&mut self, start: u32) -> Result<Option<u32>, Halt> {
        Ok(self.heap_size(start))
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        let thread = self.thread();
        let (win, env) = self.whole();
        win.set_last_error(env, thread, error).map_err(stopped)
    }
}

impl<D: DllState> Dated for Ctx<'_, '_, D> {
    fn this_year(&mut self) -> u32 {
        let wall = self.env().host.wall();
        let (year, _, _) = sake_kernel32_core::clock::today(wall.utc, wall.bias);
        sake_cpu::alu::low32(year)
    }
}

impl<D: DllState> Collated for Ctx<'_, '_, D> {
    fn first_compare(&mut self) -> bool {
        sake_kernel32_core::compare::first_compare(&mut self.base::<crate::win::kernel32::Kernel32>().dll_mut().sorting)
    }
}
