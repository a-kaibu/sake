//! 利用者の既定の地域の名前 (`default_locale_name`) と、EnumSystemLocalesEx の地域の種類の旗 (`kind_flags`)、GetLocaleInfoEx の種類の問い (`request_of`) の性質。名前を書くことと Windows 実機との照合は guest/lcdump.c の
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

#[kani::proof]
#[kani::unwind(1)]
fn locale_kind_flags() {
    // どちらの種類も LOCALE_WINDOWS (1) を持ち、NEUTRALDATA (0x10) と SPECIFICDATA (0x20) のどちらか一つだけ。
    assert_eq!(super::kind_flags(super::Kind::Neutral), 0x01 | 0x10);
    assert_eq!(super::kind_flags(super::Kind::Specific), 0x01 | 0x20);
}

#[kani::proof]
#[kani::unwind(11)]
fn locale_info_requests() {
    let lctype: u32 = kani::any();
    match super::request_of(lctype) {
        super::Request::Text(index) => assert_eq!(super::TYPES.get(index).copied(), Some(lctype)),
        super::Request::Number(index) => {
            assert_eq!(lctype, 0x2000_1004);
            assert_eq!(super::TYPES.get(index).copied(), Some(0x1004));
        }
        super::Request::Bad => assert_eq!(lctype, 0x9999),
        super::Request::Unmeasured => assert!(!super::TYPES.contains(&lctype) && lctype != 0x9999),
    }
}
