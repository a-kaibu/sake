//! GetSystemDefaultLCID などの既定の地域 (`locale_of`) の全てのコードページの設定についての性質。
//! Windows 実機との照合は guest/lcdump.c の縦断試験。

use super::locale_of;
use crate::run::CodePage;

#[kani::proof]
#[kani::unwind(1)]
fn default_locale_of_code_page() {
    assert_eq!(locale_of(CodePage::Japanese), 0x0411);
    assert_eq!(locale_of(CodePage::Western), 0x0409);
}
