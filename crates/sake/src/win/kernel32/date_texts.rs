//! 日付と時刻の文字列の処理 ([`sake_kernel32_core::dates::calls`]) の触る所を呼び出しの文脈にする。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::dates::calls::{DateTexts, Wall};
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、日付と時刻の文字列の処理の触る所にする。
pub fn date_texts<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn DateTexts {
    ctx
}

impl DateTexts for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn wall(&mut self) -> Wall {
        let wall = self.env().host.wall();
        Wall { utc: wall.utc, bias: wall.bias }
    }

    fn eras_read(&mut self) -> &mut bool {
        &mut self.dll_mut().eras_read
    }
}
