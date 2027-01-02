//! 記憶域の番号の処理 ([`sake_kernel32_core::thread::tls::calls`]) の触る所を、呼び出しの文脈にする。

use kome::Resource;
use sake_kernel32_core::thread::tls::Slots;
use sake_kernel32_core::thread::tls::calls::SlotOwner;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::step::stopped;

/// 呼び出しの文脈を、番号の関数の触る所にする。
pub fn slot_owner<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn SlotOwner {
    ctx
}

impl SlotOwner for Ctx<'_, '_, Kernel32> {
    fn slots(&mut self) -> &mut Slots {
        &mut self.dll_mut().slots
    }

    fn clear_everywhere(&mut self, index: u32) -> Result<(), Halt> {
        for thread in needs::threads(self) {
            needs::clear_slot(self, thread, index).map_err(stopped)?;
        }
        Ok(())
    }

    fn expand(&mut self) -> Result<Result<(), Resource>, Halt> {
        needs::expand_slots(self, self.thread()).map_err(stopped)
    }
}
