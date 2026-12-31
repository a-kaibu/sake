//! コードページの変換の処理 ([`sake_kernel32_core::codepage::calls`]) の触る所を呼び出しの文脈にする。

use kome::ProcessId;
use crate::end::End;
use crate::guest::Va;
use crate::win::Env;
use crate::win::kernel32::vm::ended;
use sake_kernel32_core::codepage::CodePage;
pub use sake_kernel32_core::codepage::calls::{Conversions, Length};
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 入力の長さの引数 ([`sake_kernel32_core::codepage::calls::length`])。
///
/// # Errors
/// -1 より小さい長さは扱わない使い方。
pub fn length(api: &'static str, value: u32) -> Result<Length, End> {
    sake_kernel32_core::codepage::calls::length(value).map_err(|halt| ended(api, halt))
}

/// ゲストのバイト列 ([`sake_kernel32_core::codepage::calls::read_bytes`])。
///
/// # Errors
/// kome の失敗。
pub fn read_bytes(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u8>>, End> {
    sake_kernel32_core::codepage::calls::read_bytes(Guest::new(env, process), Va::new(at), len).map(|read| read.map(|bytes| bytes.into_vec())).map_err(|halt| ended("ReadString", halt))
}

/// ゲストの UTF-16 の列 ([`sake_kernel32_core::codepage::calls::read_units`])。
///
/// # Errors
/// kome の失敗。
pub fn read_units(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u16>>, End> {
    sake_kernel32_core::codepage::calls::read_units(Guest::new(env, process), Va::new(at), len).map(|read| read.map(|units| units.into_vec())).map_err(|halt| ended("ReadString", halt))
}

/// 呼び出しの文脈を、変換の処理の触る所にする。
pub fn conversions<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Conversions {
    ctx
}

impl Conversions for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn thread_page(&self, code_page: u32) -> Option<u32> {
        self.core().thread_page(self.thread(), code_page)
    }
}
