//! コードページ 65001 (UTF-8) の変換。Windows 11 実機 (808、guest/utf8conv.golden) で測った規則:
//!
//! - UTF-8 から UTF-16: 先頭のバイトが C2..F4 でなければ (続きのバイト 80..BF、C0・C1、F5..FF) そのバイトだけが U+FFFD。
//!   2 バイト目が続きのバイトでない (か無い) なら先頭のバイトだけが U+FFFD。2 バイト目が続きのバイトでも、先頭のバイト
//!   との組が許されない (E0 の 80..9F、ED の A0..BF、F0 の 80..8F、F4 の 90..BF: 冗長な形・代用の範囲・U+10FFFF の先)
//!   なら、その 2 バイトが一つの U+FFFD。3 バイト目・4 バイト目が続きのバイトでない (か無い) なら、そこまでの
//!   バイトが一つの U+FFFD。U+10000 以上は代用の組。BOM と U+FFFE・U+FFFF もそのまま文字。
//! - UTF-16 から UTF-8: 組になった代用は一つの 4 バイトの文字、組にならない代用の単位は一つずつ EF BF BD (U+FFFD)。
//! - 入れ物が足りなければ: UTF-16 へは入るだけの単位 (代用の組の前半だけでも) を、UTF-8 へは入るだけの文字を書く。

/// U+FFFD。
const REPLACEMENT: u16 = 0xFFFD;

/// 続きのバイトか。
///
/// # 契約
/// - 後: 0x80..=0xBF なら真 @kani(codepage_utf8_decode_is_measured)
///
/// 篩型で絞らない: バイトはどの値でも (範囲を比べるだけ)
#[flux_rs::spec(fn(u8) -> bool)]
const fn continuation(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// 先頭のバイトの、続きのバイトの数と 2 バイト目に許す範囲。
///
/// # 契約
/// - 拒む: C2..F4 でなければ `None`
/// - 後: 続きの数 (1..=3) と、2 バイト目の下限と上限 @kani(codepage_utf8_decode_is_measured)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u8) -> Option<(usize, u8, u8)>)]
const fn lead(byte: u8) -> Option<(usize, u8, u8)> {
    match byte {
        0xC2..=0xDF => Some((1, 0x80, 0xBF)),
        0xE0 => Some((2, 0xA0, 0xBF)),
        0xE1..=0xEC | 0xEE..=0xEF => Some((2, 0x80, 0xBF)),
        0xED => Some((2, 0x80, 0x9F)),
        0xF0 => Some((3, 0x90, 0xBF)),
        0xF1..=0xF3 => Some((3, 0x80, 0xBF)),
        0xF4 => Some((3, 0x80, 0x8F)),
        _ => None,
    }
}

/// 列の始まりの一つの文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    /// 文字 (変換できない列は U+FFFD)。
    pub(crate) scalar: u32,
    /// 読んだバイトの数 (1..=4)。
    pub(crate) len: usize,
    /// 変換できない列だったか。
    pub(crate) invalid: bool,
}

/// 空でない列の始まりの一つの文字を読む。
///
/// # 契約
/// - 拒む: 空の列は `None`
/// - 後: 実機の読み方 (モジュールの文書) の文字と読んだバイトの数 (1..=列の長さ) @kani(codepage_utf8_decode_is_measured) @test(sake::guests utf8conv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Step>)]
pub(crate) fn step(bytes: &[u8]) -> Option<Step> {
    let (&first, tail) = bytes.split_first()?;
    let bad = |len: usize| Some(Step { scalar: u32::from(REPLACEMENT), len, invalid: true });
    if first < 0x80 {
        return Some(Step { scalar: u32::from(first), len: 1, invalid: false });
    }
    let Some((more, low, high)) = lead(first) else { return bad(1) };
    let mut scalar = u32::from(first) & (0x7F >> more.saturating_add(1));
    for at in 0..more {
        let Some(&byte) = tail.get(at) else { return bad(at.saturating_add(1)) };
        if !continuation(byte) {
            return bad(at.saturating_add(1));
        }
        if at == 0 && !(low..=high).contains(&byte) {
            return bad(2);
        }
        scalar = (scalar << 6) | u32::from(byte & 0x3F);
    }
    Some(Step { scalar, len: more.saturating_add(1), invalid: false })
}

/// 文字の UTF-16 の単位 (U+10000 以上は代用の組)。
///
/// # 契約
/// - 前: `scalar` は U+10FFFF 以下で代用の範囲でない @caller
/// - 後: 一つか二つの単位と、その数 @kani(codepage_utf8_decode_is_measured)
///
/// 篩型で絞らない: 文字はどの値でも (呼ぶ側が [`step`] の文字を渡す)
#[flux_rs::spec(fn(u32) -> ([u16; 2], usize))]
pub(crate) fn wide_units(scalar: u32) -> ([u16; 2], usize) {
    if let Ok(unit) = u16::try_from(scalar) {
        return ([unit, 0], 1);
    }
    let offset = scalar.saturating_sub(0x1_0000);
    ([low_unit(0xD800 | (offset >> 10)), low_unit(0xDC00 | (offset & 0x3FF))], 2)
}

/// 語の下位の 16 ビット。
///
/// # 契約
/// - 後: `value & 0xFFFF` @kani(codepage_utf8_decode_is_measured)
///
/// 篩型で絞らない: 語はどの値でも (下位を取るだけ)
#[flux_rs::spec(fn(u32) -> u16)]
const fn low_unit(value: u32) -> u16 {
    let [first, second, _, _] = value.to_le_bytes();
    u16::from_le_bytes([first, second])
}

/// UTF-16 の列の始まりの一つの文字の UTF-8 のバイト。
///
/// # 契約
/// - 拒む: 空の列は `None`
/// - 後: 組になった代用は 4 バイトで読んだ単位 2、組にならない代用の単位は EF BF BD で読んだ単位 1 と変換できない印、他は 1..=3 バイト @kani(codepage_utf8_encode_is_measured) @test(sake::guests utf8conv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> Option<Encoded>)]
pub(crate) fn encode_step(units: &[u16]) -> Option<Encoded> {
    let (&first, tail) = units.split_first()?;
    let (scalar, read, invalid) = match (first, tail.first()) {
        (0xD800..=0xDBFF, Some(&low @ 0xDC00..=0xDFFF)) => {
            (((u32::from(first) & 0x3FF) << 10 | (u32::from(low) & 0x3FF)).saturating_add(0x1_0000), 2, false)
        }
        (0xD800..=0xDFFF, _) => (u32::from(REPLACEMENT), 1, true),
        _ => (u32::from(first), 1, false),
    };
    let mut bytes = [0u8; 4];
    let len = match scalar {
        0..=0x7F => {
            bytes[0] = low_bits(scalar, 0x7F);
            1
        }
        0x80..=0x7FF => {
            bytes[0] = 0xC0 | low_bits(scalar >> 6, 0x1F);
            bytes[1] = 0x80 | low_bits(scalar, 0x3F);
            2
        }
        0x800..=0xFFFF => {
            bytes[0] = 0xE0 | low_bits(scalar >> 12, 0x0F);
            bytes[1] = 0x80 | low_bits(scalar >> 6, 0x3F);
            bytes[2] = 0x80 | low_bits(scalar, 0x3F);
            3
        }
        _ => {
            bytes[0] = 0xF0 | low_bits(scalar >> 18, 0x07);
            bytes[1] = 0x80 | low_bits(scalar >> 12, 0x3F);
            bytes[2] = 0x80 | low_bits(scalar >> 6, 0x3F);
            bytes[3] = 0x80 | low_bits(scalar, 0x3F);
            4
        }
    };
    Some(Encoded { bytes, len, read, invalid })
}

/// `value` の `mask` の部分のバイト。
///
/// # 契約
/// - 前: `mask` は 0xFF 以下 @caller
/// - 後: `value & mask` @kani(codepage_utf8_encode_is_measured)
///
/// 篩型で絞らない: 語はどの値でも (印で切るだけ)
#[flux_rs::spec(fn(u32, u32) -> u8)]
const fn low_bits(value: u32, mask: u32) -> u8 {
    let [low, _, _, _] = (value & mask).to_le_bytes();
    low
}

/// UTF-16 の一つの文字の UTF-8。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Encoded {
    /// バイト (`len` 個)。
    pub(crate) bytes: [u8; 4],
    /// バイトの数 (1..=4)。
    pub(crate) len: usize,
    /// 読んだ単位の数 (1 か 2)。
    pub(crate) read: usize,
    /// 組にならない代用だったか。
    pub(crate) invalid: bool,
}

/// UTF-8 の列を UTF-16 にした結果。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Decoded {
    /// 書いた (大きさを問うなら数えた) 単位。
    pub(crate) units: Vec<u16>,
    /// 入れ物が足りずに止まった。
    pub(crate) short: bool,
    /// 変換できない列があった (入れ物に入らなかった分も含めて列の全体で)。
    pub(crate) invalid: bool,
}

/// UTF-8 の列を、`capacity` 単位 (`None` なら大きさを問う) の入れ物へ変える。
///
/// # 契約
/// - 後: 入るだけの単位 (代用の組の前半だけでも)、足りなかったか、列に変換できない列があったか @test(sake::guests utf8conv::the_default_host_matches_windows) @kani(codepage_utf8_decode_is_measured)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Option<usize>) -> Decoded)]
pub(crate) fn decode(bytes: &[u8], capacity: Option<usize>) -> Decoded {
    let mut decoded = Decoded { units: Vec::new(), short: false, invalid: false };
    let mut rest = bytes;
    while let Some(read) = step(rest) {
        decoded.invalid |= read.invalid;
        let (units, count) = wide_units(read.scalar);
        for unit in units.iter().take(count) {
            if capacity.is_some_and(|room| decoded.units.len() >= room) {
                decoded.short = true;
            } else {
                decoded.units.push(*unit);
            }
        }
        rest = rest.get(read.len..).unwrap_or_default();
    }
    decoded
}

/// UTF-16 の列を UTF-8 にした結果。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Utf8Filled {
    /// 書いた (大きさを問うなら数えた) バイト。
    pub(crate) bytes: Vec<u8>,
    /// 入れ物が足りずに止まった。
    pub(crate) short: bool,
    /// 組にならない代用があった (列の全体で)。
    pub(crate) invalid: bool,
}

/// UTF-16 の列を、`capacity` バイト (`None` なら大きさを問う) の入れ物へ変える。
///
/// # 契約
/// - 後: 入るだけの文字のバイト (入らない文字の後ろは書かない)、足りなかったか、列に組にならない代用があったか @test(sake::guests utf8conv::the_default_host_matches_windows) @kani(codepage_utf8_encode_is_measured)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16], Option<usize>) -> Utf8Filled)]
pub(crate) fn encode(units: &[u16], capacity: Option<usize>) -> Utf8Filled {
    let mut filled = Utf8Filled { bytes: Vec::new(), short: false, invalid: false };
    let mut rest = units;
    while let Some(char) = encode_step(rest) {
        filled.invalid |= char.invalid;
        if filled.short || capacity.is_some_and(|room| filled.bytes.len().saturating_add(char.len) > room) {
            filled.short = true;
        } else {
            filled.bytes.extend(char.bytes.iter().take(char.len));
        }
        rest = rest.get(char.read..).unwrap_or_default();
    }
    filled
}
