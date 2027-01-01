//! スレッドを作る処理 ([`sake_kernel32_core::thread::calls::creating`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::thread::calls::creating::{Creating, Newborn};
use sake_pe::StackSizes;
use sake_winapi::args::Param;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::TlsReason;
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
