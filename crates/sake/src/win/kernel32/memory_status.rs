//! メモリの状態の処理 ([`sake_kernel32_core::memory::status`]) の触る所を、呼び出しの文脈にする。

pub use sake_kernel32_core::memory::status::{MemoryStatus, PHYSICAL_LIMIT, global_memory_status, global_memory_status_ex};
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// 呼び出しの文脈を、メモリの状態の処理の触る所にする。
pub fn status<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn MemoryStatus {
    ctx
}

impl MemoryStatus for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn allocated_bytes(&self) -> u32 {
        needs::allocated_bytes(self)
    }
}
