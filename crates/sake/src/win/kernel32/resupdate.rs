//! 資源の書き換えの覚え ([`sake_winfiles::resupdate`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::files::names::NamePage;
use sake_winapi::guest::Guest;
pub use sake_winfiles::resupdate::{Stage, Update, Updates, Updating};

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、資源の書き換えの触る所にする。
pub fn updating<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Updating {
    ctx
}

impl Updating for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn updates(&mut self) -> &mut Updates {
        &mut self.dll_mut().updates
    }

    fn name_page(&self) -> NamePage {
        NamePage { region: self.core().code_page, kind: self.view().own.kernel32.name_kind }
    }
}
