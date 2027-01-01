//! 文字列の比較の処理 ([`sake_kernel32_core::compare`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::codepage::CodePage;
pub use sake_kernel32_core::compare::Collation;
use sake_kernel32_core::compare::mapping::Keying;
use sake_kernel32_core::sortkey::ready::Sorting;
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、比べる処理の触る所にする。
pub fn collation<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Collation {
    ctx
}

/// 呼び出しの文脈を、`LCMapStringA` の触る所にする。
pub fn keying<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Keying {
    ctx
}

impl Collation for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn thread_lcid(&self) -> Option<u32> {
        self.core().thread_locale(self.thread()).map(|locale| locale.lcid)
    }

    fn sorting(&mut self) -> &mut Sorting {
        &mut self.dll_mut().sorting
    }
}
