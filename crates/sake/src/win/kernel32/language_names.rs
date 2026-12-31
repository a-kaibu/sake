//! 言語の名前の処理 ([`sake_kernel32_core::language::calls`]) の触る所を、呼び出しの文脈にする。kernel32 と version が使う。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::language::calls::Languages;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::{Ctx, SetsLastError};
use crate::win::kernel32::needs;
use crate::win::step::stopped;

/// 呼び出しの文脈を、言語の名前の関数の触る所にする。
pub fn language_names<'a, L: SetsLastError>(ctx: &'a mut Ctx<'_, '_, L>) -> &'a mut dyn Languages {
    ctx
}

impl<L: SetsLastError> Languages for Ctx<'_, '_, L> {
    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn load_names(&mut self) -> Result<(), Halt> {
        if needs::load_language_names(self) {
            self.set_last_error(WinError::SUCCESS).map_err(stopped)?;
        }
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}
