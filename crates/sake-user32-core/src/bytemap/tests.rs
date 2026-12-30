//! 一バイトの写しの性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{Letter, Mapping, japanese_byte_maps_hold, letter_byte};

/// 日本語の設定の一バイトの写しは、日本語版 Windows 実機 (guest/oemchar.ja-golden・guest/charlower.ja-golden) と同じ
/// (Kani の `user_japanese_byte_maps` と同じ性質を、全てのバイトで確かめる)。
#[test]
fn japanese_oem_and_ansi_bytes_stay() {
    for byte in 0..=u8::MAX {
        for mapping in [Mapping::ToChar, Mapping::ToOem, Mapping::Letter(Letter::Lower), Mapping::Letter(Letter::Upper)] {
            japanese_byte_maps_hold(mapping, byte);
        }
    }
}

proptest! {
    /// CharLowerA・CharUpperA の一つの文字は、ASCII のバイトでは ASCII の小文字・大文字になる (どの設定でも)。
    #[test]
    fn one_ascii_letter_changes_case(byte in 0u8..0x80) {
        for pages in [CodePage::Western, CodePage::Japanese] {
            prop_assert_eq!(letter_byte(pages, Letter::Lower, byte), Some(byte.to_ascii_lowercase()));
            prop_assert_eq!(letter_byte(pages, Letter::Upper, byte), Some(byte.to_ascii_uppercase()));
        }
    }
}
