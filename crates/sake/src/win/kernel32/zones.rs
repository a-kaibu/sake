//! タイム ゾーンの処理 ([`sake_kernel32_core::zone::calls`]) の触る所を、呼び出しの文脈にする。

pub use sake_kernel32_core::zone::calls::{Zoned, get_dynamic_time_zone_information, get_time_zone_information_for_year, system_time_to_tz_specific_local_time, tz_specific_local_time_to_system_time};
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、タイム ゾーンの処理の触る所にする。
pub fn zoned<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Zoned {
    ctx
}

impl Zoned for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn bias(&mut self) -> i32 {
        self.env().host.wall().bias
    }

    fn page(&self) -> CodePage {
        self.core().code_page
    }

    fn zones_used(&mut self) -> &mut bool {
        &mut self.dll_mut().zones_used
    }

    fn last_zone(&mut self) -> &mut Option<String> {
        &mut self.dll_mut().last_zone
    }
}
