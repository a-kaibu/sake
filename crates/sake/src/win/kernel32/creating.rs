//! スレッドを作る処理 ([`sake_kernel32_core::thread::calls::creating`]) と、説明 ([`sake_kernel32_core::thread::calls::describing`])・
//! レジスタ ([`sake_kernel32_core::thread::calls::registers`]) の処理の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::thread::calls::creating::{Creating, Newborn};
use sake_kernel32_core::thread::calls::describing::Describing;
use sake_kernel32_core::thread::calls::registers::Registers;
use sake_pe::StackSizes;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Param;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::{ThreadId, TlsReason};
use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;

/// 呼び出しの文脈を、スレッドを作る関数の触る所にする。
pub fn creating<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Creating {
    ctx
}

impl Creating for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn image_stack(&self) -> StackSizes {
        self.core().stack
    }

    fn bear(&mut self, Newborn { start, parameter: Param(parameter), stack, begin }: Newborn) -> Result<Option<u32>, Halt> {
        // 作れない資源の種類は、答えでは区別しない (どれも ERROR_NOT_ENOUGH_MEMORY)。
        Ok(needs::spawn(self, start, parameter, stack, TlsReason::ThreadAttach, begin).map_err(stopped)?.ok())
    }
}

/// 呼び出しの文脈を、スレッドの説明の関数の触る所にする。
pub fn describing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Describing {
    ctx
}

impl Describing for Ctx<'_, '_, Kernel32> {
    fn heap(&mut self) -> &mut dyn Blocks {
        self
    }
}

/// 呼び出しの文脈を、レジスタを読む関数の触る所にする。
pub fn registers<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Registers {
    ctx
}

impl Registers for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        Creating::guest(self)
    }

    fn seen(&self, thread: ThreadId) -> Result<sake_cpu::Cpu, Halt> {
        needs::seen_registers(self, thread).map_err(stopped)
    }
}
