//! 利用者の既定の地域の名前 (`default_locale_name`) の性質。名前を書くことと Windows 実機との照合は guest/lcdump.c の
//! 縦断試験。

use super::default_locale_name;
use crate::run::CodePage;

#[kani::proof]
#[kani::unwind(7)]
fn default_locale_names() {
    assert_eq!(default_locale_name(CodePage::Japanese).as_bytes(), b"ja-JP");
    assert_eq!(default_locale_name(CodePage::Western).as_bytes(), b"en-US");
    // どちらも終わりの 0 を足して 6 単位。
    assert_eq!(default_locale_name(CodePage::Japanese).len() + 1, 6);
    assert_eq!(default_locale_name(CodePage::Western).len() + 1, 6);
}
