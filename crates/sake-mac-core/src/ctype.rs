//! C のロケールの文字の種類 (`_DefaultRuneLocale` と `__maskrune`)。値は macOS の答え (kikizake の組 dynamic)。

/// 文字の種類のビット (`<_ctype.h>` の `_CTYPE_*`)。下の八ビットは数字の値。
const ALPHA: u32 = 0x100;
const CONTROL: u32 = 0x200;
const DIGIT: u32 = 0x400;
const GRAPH: u32 = 0x800;
const LOWER: u32 = 0x1000;
const PUNCTUATION: u32 = 0x2000;
const SPACE: u32 = 0x4000;
const UPPER: u32 = 0x8000;
const HEXADECIMAL: u32 = 0x1_0000;
const BLANK: u32 = 0x2_0000;
const PRINTABLE: u32 = 0x4_0000;

/// `__runetype` が始まる位置。
pub const TYPES: usize = 60;
/// `_DefaultRuneLocale` の、`__runetype`・`__maplower`・`__mapupper` の終わりまでの長さ。
pub const LENGTH: usize = TYPES + 3 * 4 * 256;

/// `byte` の種類と、16 進の数字の値。128 から先は C のロケールの文字ではない。
///
/// # 契約
/// - 後: 標準の C の分類 (`is_ascii_*`) と同じ @test(a_character_has_its_classes)
#[must_use]
pub fn kind(byte: u8) -> u32 {
    let digit = match byte {
        b'0'..=b'9' => u32::from(byte.wrapping_sub(b'0')),
        b'A'..=b'F' => u32::from(byte.wrapping_sub(b'A')).saturating_add(10),
        b'a'..=b'f' => u32::from(byte.wrapping_sub(b'a')).saturating_add(10),
        _ => 0,
    };
    let classes = match byte {
        b'\t' => CONTROL | SPACE | BLANK,
        b'\n'..=b'\r' => CONTROL | SPACE,
        0..=31 | 127 => CONTROL,
        b' ' => SPACE | BLANK | PRINTABLE,
        b'0'..=b'9' => DIGIT | HEXADECIMAL | GRAPH | PRINTABLE,
        b'A'..=b'F' => ALPHA | UPPER | HEXADECIMAL | GRAPH | PRINTABLE,
        b'G'..=b'Z' => ALPHA | UPPER | GRAPH | PRINTABLE,
        b'a'..=b'f' => ALPHA | LOWER | HEXADECIMAL | GRAPH | PRINTABLE,
        b'g'..=b'z' => ALPHA | LOWER | GRAPH | PRINTABLE,
        33..=126 => PUNCTUATION | GRAPH | PRINTABLE,
        128..=255 => 0,
    };
    classes | digit
}

/// `_DefaultRuneLocale` の中身。関数の番地の欄 (`__sgetrune`・`__sputrune`) は 0。
///
/// # 契約
/// - 後: 長さは [`LENGTH`] で、[`TYPES`] から種類・小文字・大文字の 256 語が並ぶ @test(the_locale_lays_out_its_tables)
#[must_use]
pub fn locale() -> Vec<u8> {
    let mut locale = b"RuneMagANONE".to_vec();
    locale.resize(56, 0);
    // (`__invalid_rune`)
    locale.extend_from_slice(&0xFFFD_u32.to_le_bytes());
    locale.extend((0..=u8::MAX).flat_map(|byte| kind(byte).to_le_bytes()));
    locale.extend((0..=u8::MAX).flat_map(|byte| u32::from(byte.to_ascii_lowercase()).to_le_bytes()));
    locale.extend((0..=u8::MAX).flat_map(|byte| u32::from(byte.to_ascii_uppercase()).to_le_bytes()));
    locale
}

/// `__tolower(c)` (C の地域): 英大文字だけ小文字にする。
///
/// # 契約
/// - 後: `A` から `Z` は小文字、ほか (負の値と 127 より大きい値も) はそのまま @test(only_capitals_are_lowered)
#[must_use]
pub const fn lowered(c: i32) -> i32 {
    match c {
        65..=90 => c.wrapping_add(32),
        _ => c,
    }
}

/// `__toupper(c)` (C の地域): 英小文字だけ大文字にする。
///
/// # 契約
/// - 後: `a` から `z` は大文字、ほか (負の値と 127 より大きい値も) はそのまま @test(only_small_letters_are_raised)
#[must_use]
pub const fn raised(c: i32) -> i32 {
    match c {
        97..=122 => c.wrapping_sub(32),
        _ => c,
    }
}

#[cfg(test)]
mod tests;
