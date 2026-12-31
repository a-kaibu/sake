//! 文の処理 ([`sake_kernel32_core::message::calls`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::memory::heaps::Which;
use sake_kernel32_core::message::calls::Formatting;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};

/// 呼び出しの文脈を、文の処理の触る所にする。
pub fn formatting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Formatting {
    ctx
}

impl Formatting for Ctx<'_, '_, Kernel32> {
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

    fn first_missing(&mut self, language: u32) -> bool {
        self.dll_mut().missing_languages.insert(language)
    }

    fn alloc(&mut self, size: u32) -> Result<Option<u32>, Halt> {
        let word = needs::word(self);
        let (win, env) = self.whole();
        win.arena_step(env, word, |arena| arena.alloc(Which::Process, size, false))
    }

    fn narrow(&self, units: &[u16]) -> Option<Vec<u8>> {
        sake_winfiles::path::encode_units(units, self.core().code_page).ok()
    }
}
