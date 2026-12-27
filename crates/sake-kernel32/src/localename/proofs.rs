//! 利用者の既定の地域の名前 (`default_locale_name`) と、EnumSystemLocalesEx の地域の種類の旗 (`kind_flags`)、GetLocaleInfoEx の種類の問い (`request_of`) の性質。名前を書くことと Windows 実機との照合は guest/lcdump.c の
//! 縦断試験。

use super::default_locale_name;
use sake::run::CodePage;

/// 範囲: 利用者の既定の地域の名前は 932 で ja-JP、1252 で en-US (どちらも 0 を足して 6 単位)。
#[kani::proof]
#[kani::unwind(7)]
fn default_locale_names() {
    assert_eq!(default_locale_name(CodePage::Japanese).as_bytes(), b"ja-JP");
    assert_eq!(default_locale_name(CodePage::Western).as_bytes(), b"en-US");
    // どちらも終わりの 0 を足して 6 単位。
    assert_eq!(default_locale_name(CodePage::Japanese).len() + 1, 6);
    assert_eq!(default_locale_name(CodePage::Western).len() + 1, 6);
}

/// 範囲: EnumSystemLocalesEx の地域の種類の旗は 0x11 と 0x21。
#[kani::proof]
#[kani::unwind(1)]
fn locale_kind_flags() {
    // どちらの種類も LOCALE_WINDOWS (1) を持ち、NEUTRALDATA (0x10) と SPECIFICDATA (0x20) のどちらか一つだけ。
    assert_eq!(super::kind_flags(super::Kind::Neutral), 0x01 | 0x10);
    assert_eq!(super::kind_flags(super::Kind::Specific), 0x01 | 0x20);
}

/// 範囲: GetLocaleInfoEx の種類の問いは表の種類・数の組・誤りと測っていないものに分かれる。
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

/// 既定の地域の表の行の答え: 行が無ければ測っていない。LOCALE_RETURN_NUMBER の有無で数か文字列を選び、無ければ
/// ERROR_INVALID_FLAGS。
#[kani::proof]
#[kani::unwind(1)]
fn locale_default_lookup() {
    let present: bool = kani::any();
    let number: bool = kani::any();
    let has_text: bool = kani::any();
    let value: Option<u32> = kani::any();
    let entry = sake_kernel32_core::locale::names::Defaulted { name: "ja-JP", lctype: kani::any(), text: if has_text { Some("x") } else { None }, number: value };
    let answer = super::answer_of(if present { Some(&entry) } else { None }, number);
    match (present, number, has_text, value) {
        (false, ..) => assert!(matches!(answer, super::Defaulted::Unmeasured)),
        (true, true, _, Some(value)) => assert!(matches!(answer, super::Defaulted::Number(got) if got == value)),
        (true, false, true, _) => assert!(matches!(answer, super::Defaulted::Text(_))),
        (true, true, _, None) | (true, false, false, _) => assert!(matches!(answer, super::Defaulted::Bad)),
    }
}

/// GetLocaleInfoW が扱う地域の番号は 0x411・0x409・既定の二つだけ。
#[kani::proof]
#[kani::unwind(6)]
fn locale_id_names() {
    let locale: u32 = kani::any();
    let japanese: bool = kani::any();
    let code_page = if japanese { sake::run::CodePage::Japanese } else { sake::run::CodePage::Western };
    let name = super::lcid_name(locale, code_page);
    assert!(name.is_some() == matches!(locale, 0 | 0x411 | 0x409 | 0x400 | 0x800));
    assert!(matches!(super::lcid_name(0x411, code_page), Some("ja-JP")));
    assert!(matches!(super::lcid_name(0x800, sake::run::CodePage::Western), Some("en-US")));
    assert!(matches!(super::lcid_name(0, sake::run::CodePage::Japanese), Some("ja-JP")));
}
