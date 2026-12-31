//! 標準のハンドルの処理 ([`sake_kernel32_core::handles::standard`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::Handle;
use sake_kernel32_core::handles::standard::StandardHandles;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、標準のハンドルの関数の触る所にする。
pub fn standard_handles<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn StandardHandles {
    ctx
}

impl StandardHandles for Ctx<'_, '_, Kernel32> {
    fn standard(&mut self) -> &mut [Handle; 3] {
        &mut self.dll_mut().std_handles
    }
}
