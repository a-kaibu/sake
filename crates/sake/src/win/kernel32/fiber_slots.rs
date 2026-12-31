//! ファイバーごとの記憶域の処理 ([`sake_kernel32_core::thread::fls::calls`]) の触る所を、呼び出しの文脈にする。

use kome::ThreadId;
use sake_kernel32_core::thread::fls::Fls;
use sake_kernel32_core::thread::fls::calls::FiberSlots;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、記憶域の関数の触る所にする。
pub fn fiber_slots<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn FiberSlots {
    ctx
}

impl FiberSlots for Ctx<'_, '_, Kernel32> {
    fn fls(&mut self) -> &mut Fls<ThreadId> {
        &mut self.dll_mut().fls
    }

    fn current(&self) -> ThreadId {
        self.thread()
    }

    fn wide(&self) -> bool {
        self.view().is_wide()
    }
}
