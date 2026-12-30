//! 名前を調べる処理 ([`sake_winfiles::looking`]) の触る所を、実行の文脈で与える。

use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::pipe::naming as pipes;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winfiles::looking::Looking;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 名前を調べる関数の触る所。
#[must_use]
pub fn looking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Looking {
    ctx
}

impl Looking for Ctx<'_, '_, Kernel32> {
    fn pipe_attributes(&mut self, name: Va, chars: Chars) -> Result<Option<Result<u32, WinError>>, Halt> {
        pipes::open::look(self, name, chars)
    }
}
