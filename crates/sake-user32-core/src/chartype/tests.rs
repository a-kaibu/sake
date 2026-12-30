//! 文字の種類の性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::codepage::cp932;
use sake_winapi::args::{Number, WideUnit};

use super::ansi_unit;
use super::calls::{is_char_alpha_a, is_char_alpha_numeric_a, is_char_alpha_numeric_w, is_char_alpha_w, is_char_lower_a, is_char_lower_w, is_char_upper_a, is_char_upper_w};

#[test]
fn only_lead_and_unassigned_bytes_are_not_letters() {
    for byte in 0..=u8::MAX {
        assert!(ansi_unit(CodePage::Western, byte).is_some());
        assert!(!cp932::is_lead(byte) || ansi_unit(CodePage::Japanese, byte).is_none());
        assert!(!byte.is_ascii() || ansi_unit(CodePage::Japanese, byte) == Some(u16::from(byte)));
    }
}

fn truth(answer: Result<sake_winapi::step::Answer, sake_winapi::step::Halt>) -> Result<bool, TestCaseError> {
    match answer {
        Ok(answer) => Ok(answer.value != 0),
        Err(_) => Err(TestCaseError::fail("stopped")),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ASCII は、A も W も、表を引かない数え方と同じ。
    #[test]
    fn ascii_answers_like_the_plain_count(byte in 0u8..128, high in any::<u8>(), japanese in any::<bool>()) {
        let pages = if japanese { CodePage::Japanese } else { CodePage::Western };
        let text = Number(u32::from_le_bytes([byte, high, 0, 0]));
        let wide = u32::from(byte);
        prop_assert_eq!(truth(is_char_alpha_a(pages, (text,)))?, byte.is_ascii_alphabetic());
        prop_assert_eq!(truth(is_char_alpha_w((), (WideUnit(wide),)))?, byte.is_ascii_alphabetic());
        prop_assert_eq!(truth(is_char_alpha_numeric_a(pages, (text,)))?, byte.is_ascii_alphanumeric());
        prop_assert_eq!(truth(is_char_alpha_numeric_w((), (WideUnit(wide),)))?, byte.is_ascii_alphanumeric());
        prop_assert_eq!(truth(is_char_upper_a(pages, (text,)))?, byte.is_ascii_uppercase());
        prop_assert_eq!(truth(is_char_upper_w((), (WideUnit(wide),)))?, byte.is_ascii_uppercase());
        prop_assert_eq!(truth(is_char_lower_a(pages, (text,)))?, byte.is_ascii_lowercase());
        prop_assert_eq!(truth(is_char_lower_w((), (WideUnit(wide),)))?, byte.is_ascii_lowercase());
    }
}
