//! コンソールの証明。

use super::Console;
use crate::run::CodePage;

/// どのサブシステムでも、コンソールのコードページがあるのはコンソールのサブシステムのときだけで、その番号は
/// 地域の設定の OEM コードページ。
#[kani::proof]
#[kani::unwind(1)]
fn console_pages() {
    let subsystem: u16 = kani::any();
    let code_page = if kani::any() { CodePage::Japanese } else { CodePage::Western };
    let mut console = Console::default();
    assert!(console.code_page(code_page).is_none());
    console.begin(subsystem);
    let expected = match (subsystem, code_page) {
        (3, CodePage::Japanese) => Some(932),
        (3, CodePage::Western) => Some(437),
        _ => None,
    };
    assert_eq!(console.code_page(code_page), expected);
}
