//! スレッドの IME の状態の問い合わせ (user32 の `WINNLSGetEnableStatus`)。

use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::FALSE;

use crate::ask::AskCase;

#[cfg(test)]
mod tests;

/// `WINNLSGetEnableStatus(ウィンドウ)`。
///
/// # Errors
///
/// 932 の設定は扱わない。
///
/// # 契約
/// - 拒む: 932 の設定 (答えを測っていない)
/// - 後: 1252 なら ERROR_CALL_NOT_IMPLEMENTED で FALSE @test(only_the_western_page_answers) @test(sake::guests hookw::the_default_host_matches_windows)
pub fn winnls_get_enable_status(code_page: CodePage, (_,): (Hwnd,)) -> Result<Answer, Halt> {
    match code_page {
        CodePage::Western => Ok(Answer::fail(WinError::CALL_NOT_IMPLEMENTED, FALSE)),
        CodePage::Japanese => Err(Halt::Refused(Case::from(AskCase::ImeStatusJapanese))),
    }
}
