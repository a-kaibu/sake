//! 例外の処理の登録 ([`sake_kernel32_core::exception::calls`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::exception::calls::Handlers;
use sake_kernel32_core::exception::vectored::Vectored;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、例外の処理の登録の関数の触る所にする。
pub fn handlers<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Handlers {
    ctx
}

impl Handlers for Ctx<'_, '_, Kernel32> {
    fn top_filter(&mut self) -> &mut u32 {
        &mut self.dll_mut().top_filter
    }

    fn vectored(&mut self) -> &mut Vectored {
        &mut self.dll_mut().vectored
    }
}
