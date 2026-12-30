//! アトムの関数の処理 ([`sake_kernel32_core::atoms::calls`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::atoms::Atoms;
pub use sake_kernel32_core::atoms::calls::Desk;
use sake_kernel32_core::atoms::calls::Scope;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;

/// 表の行が処理の関数に渡す状態。
pub fn desk<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Desk {
    ctx
}

impl Desk for Ctx<'_, '_, Kernel32> {
    fn table(&mut self, scope: Scope) -> &mut Atoms {
        let dll = self.dll_mut();
        match scope {
            Scope::Local => &mut dll.local_atoms,
            Scope::Global => &mut dll.atoms,
        }
    }

    fn connected(&mut self) -> Result<bool, Halt> {
        Ok(needs::module_named(self, "GlobalFindAtomW", "user32.dll").map_err(stopped)?.is_some())
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}
