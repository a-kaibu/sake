//! 環境の写しの処理 ([`sake_kernel32_core::environ::calls::copies`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::environ::calls::copies::Copying;
use sake_mem::guest::PageLen;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs, vm};
use crate::win::step::stopped;

/// 呼び出しの文脈を、環境の写しの関数の触る所にする。
pub fn env_copies<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Copying {
    ctx
}

impl Copying for Ctx<'_, '_, Kernel32> {
    fn environment(&mut self) -> &mut Environment {
        &mut self.dll_mut().environment
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn allocate(&mut self, len: PageLen) -> Result<Option<Va>, Halt> {
        Ok(needs::allocate(self, len, vm::Origin::Environment).map_err(stopped)?.ok())
    }

    fn release(&mut self, base: Va) -> Result<(), Halt> {
        needs::release(self, base).map_err(stopped)
    }
}
