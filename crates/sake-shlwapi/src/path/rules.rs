//! ゲストの既定の ANSI コードページから、パスの規則 (`sake_shlwapi_core::path`) の形を作る。

use sake::run::CodePage;
use sake::win::kernel32::codepage::cp932;
use sake_shlwapi_core::path::{Form, Walk};

/// コードページ `code_page` の A の関数の形。
///
/// # 契約
/// - 後: 932 は先頭のバイトと次のバイトで一つの字、他はどのバイトも一つの字 @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids)
///
/// 篩型で絞らない: 列挙子を写すだけ
pub(super) const fn form(code_page: CodePage) -> Form {
    match code_page {
        CodePage::Japanese => Form::Ansi(Walk::Paired(cp932::is_lead)),
        CodePage::Western => Form::Ansi(Walk::Single),
    }
}

#[cfg(test)]
mod tests;
