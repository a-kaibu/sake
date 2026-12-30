//! バイトの写しの、任意の値についての性質。

use super::{Letter, Mapping, japanese_byte_maps_hold};

/// 日本語の設定の一バイトの写し (OEM と ANSI・CharLowerA の一つの文字) は、日本語版 Windows 実機の規則と同じ。任意の写し方と
/// バイト。
#[kani::proof]
#[kani::unwind(16)]
fn user_japanese_byte_maps() {
    let mapping = match kani::any::<u8>() {
        0 => Mapping::ToChar,
        1 => Mapping::ToOem,
        2 => Mapping::Letter(Letter::Lower),
        _ => Mapping::Letter(Letter::Upper),
    };
    japanese_byte_maps_hold(mapping, kani::any());
}

/// CharLowerW・CharUpperW の一つの単位の写し (`Letter::apply`) は LCMAP_LOWERCASE・LCMAP_UPPERCASE の写しで、ASCII の
/// 単位は ASCII の小文字・大文字になる。任意の ASCII の単位。
#[kani::proof]
#[kani::unwind(16)]
fn user_letter_units() {
    let byte: u8 = kani::any();
    kani::assume(byte.is_ascii());
    let unit = u16::from(byte);
    assert_eq!(Letter::Upper.apply(unit), u16::from(byte.to_ascii_uppercase()));
    assert_eq!(Letter::Lower.apply(unit), u16::from(byte.to_ascii_lowercase()));
}
