//! 文字の種類と写しの処理 ([`sake_kernel32_core::ctype::calls`]) の触る所を、呼び出しの文脈にする。

pub use sake_kernel32_core::ctype::calls::{Mapping, Typing, get_string_type_a, get_string_type_ex_w, get_string_type_w, lc_map_string_ex, lc_map_string_w, map_bytes};
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、文字の種類と写しの処理の触る所にする。
pub fn typing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Typing {
    ctx
}

impl Typing for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }
}
