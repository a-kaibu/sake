//! 環境の写し (kernel32 の `GetEnvironmentStringsA`・`GetEnvironmentStrings`・`GetEnvironmentStringsW`・
//! `FreeEnvironmentStringsA`・`FreeEnvironmentStringsW`)。
//!
//! `GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、
//! `FreeEnvironmentStringsA` がそれを返す (guest/environ.golden)。`GetEnvironmentStringsW` は同じ並びを既定の ANSI
//! コードページから UTF-16 にした写しを置く (guest/envw.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_core::end::Broken;
use sake_mem::guest::{PageLen, le_bytes};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::environ::{Environment, Placed};
use crate::word::TRUE;

/// 写しの関数の触る所。
pub trait Copying {
    /// プロセスの環境。
    fn environment(&mut self) -> &mut Environment;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 写しを置く新しい区画を取る。場所か資源が無ければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn allocate(&mut self, len: PageLen) -> Result<Option<Va>, Halt>;

    /// [`Copying::allocate`] で取った区画を外す。
    ///
    /// # Errors
    /// 外せない内部の障害。
    fn release(&mut self, base: Va) -> Result<(), Halt>;
}

/// 無いはずのこと。
const fn lost(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 環境の写しを新しい区画に置いて番地を返す。
fn copy_out(state: &mut dyn Copying, form: Encoding) -> Result<Answer, Halt> {
    let code_page = state.code_page();
    let block = match form {
        Encoding::Ansi => state.environment().block(code_page).map_err(lost)?,
        Encoding::Wide => le_bytes(&state.environment().wide_block(code_page).map_err(lost)?),
    };
    let len = u32::try_from(block.len()).ok().and_then(PageLen::granules).ok_or(lost("環境の長さ"))?;
    let Some(base) = state.allocate(len)? else { return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)) };
    state.guest().write(base, &block).map_err(|_| lost("環境の写しを書けない"))?;
    state.environment().placed(form, Placed { base: base.get(), len: len.get() });
    Ok(Answer::new(base.get()))
}

/// `GetEnvironmentStringsA()` と接尾辞の無い `GetEnvironmentStrings()`。
///
/// # 契約
/// - 後: 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた写しを新しい区画に置いて番地を返す。区画を取れなければ ERROR_NOT_ENOUGH_MEMORY で 0 @test(a_copy_is_returned_once) @test(sake::guests environ::the_default_host_matches_windows)
///
/// # Errors
/// 環境を読み書きできない内部の障害と kome の失敗。
pub fn get_environment_strings_a(state: &mut dyn Copying, (): ()) -> Result<Answer, Halt> {
    copy_out(state, Encoding::Ansi)
}

/// `GetEnvironmentStringsW()`。
///
/// # 契約
/// - 後: [`get_environment_strings_a`] と同じ並びの UTF-16 の写し @test(a_copy_is_returned_once) @test(sake::guests envw::the_default_host_matches_windows)
///
/// # Errors
/// [`get_environment_strings_a`] と同じ。
pub fn get_environment_strings_w(state: &mut dyn Copying, (): ()) -> Result<Answer, Halt> {
    copy_out(state, Encoding::Wide)
}

/// 形 `form` の写し `block` を返す。
fn free(state: &mut dyn Copying, block: Va, form: Encoding, other: Kernel32Case) -> Result<Answer, Halt> {
    if !state.environment().freed(form, block.get()) {
        return Err(Halt::Refused(other.into()));
    }
    state.release(block)?;
    Ok(Answer::new(TRUE))
}

/// `FreeEnvironmentStringsA(写し)`。
///
/// # 契約
/// - 拒む: GetEnvironmentStringsA の返していない指し先は扱わない使い方
/// - 後: 写しの区画を外して TRUE @test(a_copy_is_returned_once) @test(sake::guests environ::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと区画を外せない内部の障害。
pub fn free_environment_strings_a(state: &mut dyn Copying, (block,): (Va,)) -> Result<Answer, Halt> {
    free(state, block, Encoding::Ansi, Kernel32Case::NotEnvironmentStringsA)
}

/// `FreeEnvironmentStringsW(写し)`。
///
/// # 契約
/// - 拒む: GetEnvironmentStringsW の返していない指し先は扱わない使い方
/// - 後: 写しの区画を外して TRUE @test(a_copy_is_returned_once) @test(sake::guests envw::the_default_host_matches_windows)
///
/// # Errors
/// [`free_environment_strings_a`] と同じ。
pub fn free_environment_strings_w(state: &mut dyn Copying, (block,): (Va,)) -> Result<Answer, Halt> {
    free(state, block, Encoding::Wide, Kernel32Case::NotEnvironmentStringsW)
}
