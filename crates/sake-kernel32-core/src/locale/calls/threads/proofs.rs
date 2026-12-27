//! 既定の地域の Kani ハーネス。

use super::locale_of;
use crate::codepage::CodePage;

/// 範囲: locale_of の両方のコードページの設定。
#[kani::proof]
#[kani::unwind(1)]
fn default_locale_of_code_page() {
    assert_eq!(locale_of(CodePage::Japanese), 0x0411);
    assert_eq!(locale_of(CodePage::Western), 0x0409);
}
