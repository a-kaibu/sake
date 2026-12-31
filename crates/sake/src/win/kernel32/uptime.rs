//! 起動からの時計の処理 ([`sake_kernel32_core::clock::calls::Uptime`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::clock::calls::Uptime;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::ticks::tick_count_millis;

/// 呼び出しの文脈を、起動からの時計の関数の触る所にする。
pub fn uptime<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Uptime {
    ctx
}

impl Uptime for Ctx<'_, '_, Kernel32> {
    fn millis(&self) -> u64 {
        tick_count_millis(self.now())
    }
}
