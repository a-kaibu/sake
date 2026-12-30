//! 代理の組と、文字の番号とバイトの行き来。

use super::*;

/// サロゲートの範囲。
const SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDFFF;

/// 上位のサロゲートの範囲。
pub(super) const HIGH: std::ops::RangeInclusive<u16> = 0xD800..=0xDBFF;

/// 下位のサロゲートの範囲。
pub(super) const LOW: std::ops::RangeInclusive<u16> = 0xDC00..=0xDFFF;

/// 単位を一つずつ受け取って WTF-8 にする途中: 上位のサロゲートは次の単位を見るまで持っておく。
pub(super) struct Joined {
    /// 書いたバイト。
    pub(super) bytes: Vec<u8>,
    /// まだ書いていない上位のサロゲート。
    pub(super) high: Option<u16>,
}

impl Joined {
    /// 単位を一つ足す。
    ///
    /// # 契約
    /// - 後: 持っていた上位と下位のサロゲートは組の符号点で書き、他は持っていた上位を一つで書いてから単位を足す (上位なら持つ) @test(wide_text_round_trips_through_wtf8)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub(super) fn push(&mut self, unit: u16) {
        match self.high.take() {
            Some(high) if LOW.contains(&unit) => push_code(&mut self.bytes, pair(high, unit)),
            held => {
                if let Some(high) = held {
                    push_code(&mut self.bytes, u32::from(high));
                }
                if HIGH.contains(&unit) {
                    self.high = Some(unit);
                } else {
                    push_code(&mut self.bytes, u32::from(unit));
                }
            }
        }
    }

    /// 持っていた上位のサロゲートを一つで書いて、名前にする。
    ///
    /// # 契約
    /// - 後: 書いたバイトの名前 @test(wide_text_round_trips_through_wtf8)
    pub(super) fn finish(mut self) -> Wtf8 {
        if let Some(high) = self.high {
            push_code(&mut self.bytes, u32::from(high));
        }
        Wtf8(self.bytes)
    }
}

/// 確かめた WTF-8 の並びの先頭の符号点と残り。
///
/// # 契約
/// - 拒む: 空、WTF-8 でない並びは `None` @test(only_wtf8_bytes_are_names)
/// - 後: 先頭の符号点 (スカラー値か対になっていないサロゲート) と残り @test(code_points_follow_the_units)
pub(super) fn next_code(bytes: &[u8]) -> Option<(CodePoint, &[u8])> {
    let (code, rest) = decode(bytes)?;
    // 並びは作ったときに WTF-8 と確かめてあるので、0x10FFFF 以下でスカラー値でなければサロゲート (u16 に入る)。
    match (char::from_u32(code), u16::try_from(code)) {
        (Some(c), _) => Some((CodePoint::Char(c), rest)),
        (None, Ok(unit)) => Some((CodePoint::Lone(unit), rest)),
        (None, Err(_)) => None,
    }
}

/// 上位と下位のサロゲートの組の符号点。
///
/// # 契約
/// - 前: `high` は上位、`low` は下位のサロゲート @caller
/// - 後: 組の表す補助面の符号点 (0x10000..=0x10FFFF) @test(wide_text_round_trips_through_wtf8)
fn pair(high: u16, low: u16) -> u32 {
    let high = u32::from(high).wrapping_sub(0xD800);
    let low = u32::from(low).wrapping_sub(0xDC00);
    0x10000u32.wrapping_add(high.wrapping_shl(10)).wrapping_add(low)
}

/// 符号点 `code` (0x10FFFF 以下、サロゲートも) を一般化した UTF-8 で `bytes` へ足す。
///
/// # 契約
/// - 前: `code` は 0x10FFFF 以下 @caller
/// - 後: 1 から 4 バイトの UTF-8 の形 (サロゲートは 0xED で始まる 3 バイト) を足した @test(only_wtf8_bytes_are_names)
#[flux_rs::spec(fn(&mut Vec<u8>, u32))]
fn push_code(bytes: &mut Vec<u8>, code: u32) {
    let byte = |value: u32| value.to_le_bytes()[0];
    if code < 0x80 {
        bytes.push(byte(code));
    } else if code < 0x800 {
        bytes.extend([byte(0xC0 | (code >> 6)), byte(0x80 | (code & 0x3F))]);
    } else if code < 0x10000 {
        bytes.extend([byte(0xE0 | (code >> 12)), byte(0x80 | ((code >> 6) & 0x3F)), byte(0x80 | (code & 0x3F))]);
    } else {
        bytes.extend([byte(0xF0 | (code >> 18)), byte(0x80 | ((code >> 12) & 0x3F)), byte(0x80 | ((code >> 6) & 0x3F)), byte(0x80 | (code & 0x3F))]);
    }
}

/// 一般化した UTF-8 の符号点を一つ読む (サロゲートの 3 バイトも読む)。
///
/// # 契約
/// - 拒む: 空、続きのバイトでない、長すぎる形、0x10FFFF を超える並びは `None`
/// - 後: 先頭の符号点と残り @test(only_wtf8_bytes_are_names)
pub(super) fn decode(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let (&first, rest) = bytes.split_first()?;
    let (len, initial, low) = match first {
        0x00..=0x7F => return Some((u32::from(first), rest)),
        0xC2..=0xDF => (1usize, u32::from(first & 0x1F), 0x80u32),
        0xE0..=0xEF => (2, u32::from(first & 0x0F), 0x800),
        0xF0..=0xF4 => (3, u32::from(first & 0x07), 0x10000),
        0x80..=0xC1 | 0xF5..=0xFF => return None,
    };
    let (tail, after) = rest.split_at_checked(len)?;
    let mut code = initial;
    for &next in tail {
        if next & 0xC0 != 0x80 {
            return None;
        }
        code = (code << 6) | u32::from(next & 0x3F);
    }
    (code >= low && code <= 0x10_FFFF).then_some((code, after))
}

/// 符号点がサロゲートか。
///
/// # 契約
/// - 後: 0xD800..=0xDFFF なら真 @test(code_points_follow_the_units)
#[must_use]
pub fn is_surrogate(code: u32) -> bool {
    SURROGATES.contains(&code)
}
