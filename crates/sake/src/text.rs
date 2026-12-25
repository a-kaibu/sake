//! ゲストの文字列 (UTF-16) と、それをホストへ渡す名前 (WTF-8) の型。
//!
//! Windows の W 版の関数が受け取る文字列は UTF-16 の単位の並びで、対になっていないサロゲートも正しい値である
//! (NTFS の名前・カーネルのオブジェクトの名前は単位の並びのまま照合する)。Rust の `String` は Unicode の
//! スカラー値しか持てないので、`String::from_utf16` は対になっていないサロゲートを拒み、`from_utf16_lossy` は
//! U+FFFD に変えて別の名前にしてしまう。そのため:
//!
//! - ゲストの文字列は [`Wide`] (単位の並びのまま) で持つ。`String` へ変える関数を持たない。
//! - ホストのファイル名など、バイトの並びで渡す所は [`Wtf8`] (WTF-8、対になっていないサロゲートを 3 バイトで
//!   書く UTF-8 の拡張) で渡す。単位の並みへ損なわずに戻る。サロゲートを含まなければ UTF-8 そのものなので、
//!   [`Wtf8::as_str`] は写さずに `&str` を返す。含めば `None` で、呼ぶ側はその場合を書かなければならない。
//!
//! `String::from_utf16`・`from_utf16_lossy`・`char::decode_utf16` は clippy.toml が禁じ、単位を一つずつ文字にする
//! `char::from_u32(u32::from(..))` は sake-lint の `guest-text` が禁じる (W 版の関数を足すときに壊れる道を塞ぐ)。

use std::fmt;

/// ゲストの UTF-16 の文字列 (終わりの 0 を含めない)。単位はどの値でもよい (対になっていないサロゲートも)。
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Wide(Vec<u16>);

impl Wide {
    /// 単位の並びから作る。
    ///
    /// # 契約
    /// - 後: `units` そのままの文字列 @test(wide_text_round_trips_through_wtf8)
    ///
    /// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
    #[must_use]
    #[flux_rs::spec(fn(Vec<u16>) -> Wide)]
    pub const fn new(units: Vec<u16>) -> Wide {
        Wide(units)
    }

    /// 単位の並び。
    ///
    /// # 契約
    /// - 後: 作ったときの単位の並び @test(wide_text_round_trips_through_wtf8)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[u16])]
    pub fn units(&self) -> &[u16] {
        &self.0
    }

    /// 単位の並みを取り出す。
    ///
    /// # 契約
    /// - 後: 作ったときの単位の並び @test(wide_text_round_trips_through_wtf8)
    ///
    /// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Vec<u16>)]
    pub fn into_units(self) -> Vec<u16> {
        self.0
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: 単位が一つも無ければ真 @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// WTF-8 の名前にする (損なわない)。
    ///
    /// # 契約
    /// - 後: 単位の並びを WTF-8 にした名前。[`Wtf8::to_units`] で同じ並びに戻る @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Wtf8)]
    pub fn to_wtf8(&self) -> Wtf8 {
        Wtf8::from_units(&self.0)
    }

    /// 全ての単位が ASCII なら、そのバイトの並び。
    ///
    /// # 契約
    /// - 拒む: ASCII でない単位があれば `None`
    /// - 後: 各々の単位の下位のバイトの並び @test(ascii_wide_text_is_only_ascii)
    ///
    /// 篩型で絞らない: 単位はゲストの値 (ASCII かを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<Vec<u8>>)]
    pub fn ascii(&self) -> Option<Vec<u8>> {
        self.0.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect()
    }
}

impl fmt::Debug for Wide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.to_wtf8(), f)
    }
}

/// WTF-8 の一つの符号点: Unicode のスカラー値か、対になっていないサロゲート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CodePoint {
    /// スカラー値。
    Char(char),
    /// 対になっていないサロゲート (0xD800..=0xDFFF)。
    Lone(u16),
}

impl CodePoint {
    /// ASCII の文字なら、そのバイト。
    ///
    /// # 契約
    /// - 拒む: ASCII でなければ `None`
    /// - 後: ASCII の文字のバイト @test(code_points_follow_the_units)
    ///
    /// 篩型で絞らない: 符号点はどの値でも (ASCII かを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<u8>)]
    pub fn ascii(self) -> Option<u8> {
        match self {
            CodePoint::Char(c) => u8::try_from(c).ok().filter(u8::is_ascii),
            CodePoint::Lone(_) => None,
        }
    }

    /// UTF-16 の単位 (一つか二つ) を `out` へ足す。
    ///
    /// # 契約
    /// - 後: スカラー値は UTF-16 の一つか二つの単位、対になっていないサロゲートはその単位を足した @test(code_points_follow_the_units)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 並びはどの長さでも (足すだけ)
    #[flux_rs::spec(fn(Self, &mut Vec<u16>))]
    pub fn push_units(self, out: &mut Vec<u16>) {
        match self {
            CodePoint::Char(c) => {
                let mut units = [0u16; 2];
                out.extend_from_slice(c.encode_utf16(&mut units));
            }
            CodePoint::Lone(unit) => out.push(unit),
        }
    }
}

/// WTF-8 のバイトの並び (<https://simonsapin.github.io/wtf-8/>)。対になったサロゲートは 4 バイトの一つの符号点で、
/// 対になっていないサロゲートだけを 3 バイトで書く (同じ単位の並びはいつも同じバイトになる)。比べる順は符号点の順。
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Wtf8(Vec<u8>);

/// サロゲートの範囲。
const SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDFFF;
/// 上位のサロゲートの範囲。
const HIGH: std::ops::RangeInclusive<u16> = 0xD800..=0xDBFF;
/// 下位のサロゲートの範囲。
const LOW: std::ops::RangeInclusive<u16> = 0xDC00..=0xDFFF;

impl Wtf8 {
    /// UTF-16 の単位の並びを WTF-8 にする (損なわない)。
    ///
    /// # 契約
    /// - 後: 対になったサロゲートは一つの符号点に、対になっていないサロゲートはそのまま 3 バイトにした WTF-8。[`Wtf8::to_units`] で `units` に戻る @test(wide_text_round_trips_through_wtf8)
    ///
    /// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
    #[must_use]
    #[flux_rs::spec(fn(&[u16]) -> Wtf8)]
    pub fn from_units(units: &[u16]) -> Wtf8 {
        let mut out = Joined { bytes: Vec::with_capacity(units.len()), high: None };
        for &unit in units {
            out.push(unit);
        }
        out.finish()
    }

    /// バイトの並びが WTF-8 なら、その名前。
    ///
    /// # 契約
    /// - 拒む: WTF-8 でない並び (UTF-8 の形でない、長すぎる形、0x10FFFF を超える、対になるサロゲートを別々の 3 バイトで書いた) は `None`
    /// - 後: `bytes` そのままの名前 @test(only_wtf8_bytes_are_names)
    ///
    /// 篩型で絞らない: バイトはどの値でも (確かめるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Vec<u8>) -> Option<Wtf8>)]
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Wtf8> {
        let mut rest = bytes.as_slice();
        let mut after_high = false;
        while !rest.is_empty() {
            let (code, next) = decode(rest)?;
            let unit = u16::try_from(code).ok();
            if after_high && unit.is_some_and(|unit| LOW.contains(&unit)) {
                return None;
            }
            after_high = unit.is_some_and(|unit| HIGH.contains(&unit));
            rest = next;
        }
        Some(Wtf8(bytes))
    }

    /// バイトの並び。
    ///
    /// # 契約
    /// - 後: WTF-8 のバイトの並び @test(wide_text_round_trips_through_wtf8)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// サロゲートを含まなければ、その文字列 (写さない)。
    ///
    /// # 契約
    /// - 拒む: 対になっていないサロゲートを含めば `None`
    /// - 後: 同じバイトの文字列 @test(names_without_lone_surrogates_are_strings)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<&str>)]
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: バイトが一つも無ければ真 @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 符号点の並び。
    ///
    /// # 契約
    /// - 後: 前から順の符号点 (スカラー値か対になっていないサロゲート) @test(code_points_follow_the_units)
    ///
    /// 篩型で絞らない: 並びはどの長さでも (読み分けるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Vec<CodePoint>)]
    pub fn code_points(&self) -> Vec<CodePoint> {
        let mut codes = Vec::with_capacity(self.0.len());
        let mut rest = self.0.as_slice();
        while let Some((code, after)) = next_code(rest) {
            rest = after;
            codes.push(code);
        }
        codes
    }

    /// 各々の UTF-16 の単位を `map` で写した名前。`Wtf8::from_units` に写した単位の並びを渡したのと同じ名前を、
    /// 単位の並びを作らずに一度の確保で作る (名前の照合の度に呼ぶので)。
    ///
    /// # 契約
    /// - 後: `Wtf8::from_units(&写した単位の並び)` と同じ名前 (写した後で組になるサロゲートは組にする) @test(mapping_units_is_mapping_the_unit_sequence)
    ///
    /// 篩型で絞らない: 並びはどの長さでも (写して足すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, fn(u16) -> u16) -> Wtf8)]
    pub fn map_units(&self, map: fn(u16) -> u16) -> Wtf8 {
        let mut out = Joined { bytes: Vec::with_capacity(self.0.len()), high: None };
        let mut rest = self.0.as_slice();
        while let Some((code, after)) = next_code(rest) {
            rest = after;
            match code {
                CodePoint::Char(c) => {
                    let mut units = [0u16; 2];
                    for &unit in &*c.encode_utf16(&mut units) {
                        out.push(map(unit));
                    }
                }
                CodePoint::Lone(unit) => out.push(map(unit)),
            }
        }
        out.finish()
    }

    /// UTF-16 の単位の並び。
    ///
    /// # 契約
    /// - 後: [`Wtf8::from_units`] に渡した並び (対になったサロゲートは二つの単位、対になっていないものは一つ) @test(wide_text_round_trips_through_wtf8)
    ///
    /// 篩型で絞らない: 並びはどの長さでも (読み替えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Vec<u16>)]
    pub fn to_units(&self) -> Vec<u16> {
        let mut units = Vec::with_capacity(self.0.len());
        let mut rest = self.0.as_slice();
        while let Some((code, after)) = next_code(rest) {
            rest = after;
            code.push_units(&mut units);
        }
        units
    }

    /// UTF-16 の文字列にする。
    ///
    /// # 契約
    /// - 後: [`Wtf8::to_units`] の並びの文字列 @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Wide)]
    pub fn to_wide(&self) -> Wide {
        Wide(self.to_units())
    }
}

impl From<&str> for Wtf8 {
    fn from(text: &str) -> Wtf8 {
        Wtf8(text.as_bytes().to_vec())
    }
}

impl From<String> for Wtf8 {
    fn from(text: String) -> Wtf8 {
        Wtf8(text.into_bytes())
    }
}

impl fmt::Debug for Wtf8 {
    /// `"..."` の形で、対になっていないサロゲートは `\u{d800}` と書く。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"")?;
        for code in self.code_points() {
            match code {
                CodePoint::Char(c) => write!(f, "{}", c.escape_debug())?,
                CodePoint::Lone(unit) => write!(f, "\\u{{{unit:x}}}")?,
            }
        }
        f.write_str("\"")
    }
}

/// 単位を一つずつ受け取って WTF-8 にする途中: 上位のサロゲートは次の単位を見るまで持っておく。
struct Joined {
    /// 書いたバイト。
    bytes: Vec<u8>,
    /// まだ書いていない上位のサロゲート。
    high: Option<u16>,
}

impl Joined {
    /// 単位を一つ足す。
    ///
    /// # 契約
    /// - 後: 持っていた上位と下位のサロゲートは組の符号点で書き、他は持っていた上位を一つで書いてから単位を足す (上位なら持つ) @test(wide_text_round_trips_through_wtf8)
    /// - 変える: self.bytes, self.high
    ///
    /// 篩型で絞らない: 単位は u16 の全ての値をとる
    #[flux_rs::spec(fn(&mut Self, u16))]
    fn push(&mut self, unit: u16) {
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
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Self) -> Wtf8)]
    fn finish(mut self) -> Wtf8 {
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<(CodePoint, &[u8])>)]
fn next_code(bytes: &[u8]) -> Option<(CodePoint, &[u8])> {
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
///
/// 篩型で絞らない: 範囲は呼ぶ側が確かめる (外れても桁を落とした値で、壊れない)
#[flux_rs::spec(fn(u16, u16) -> u32)]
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
/// - 変える: bytes
///
/// 篩型で絞らない: 符号点は呼ぶ側の値 (桁で分けるだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<(u32, &[u8])>)]
fn decode(bytes: &[u8]) -> Option<(u32, &[u8])> {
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
///
/// 篩型で絞らない: 値はどの u32 でも (範囲を見るだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
pub fn is_surrogate(code: u32) -> bool {
    SURROGATES.contains(&code)
}

#[cfg(test)]
mod tests {
    use super::{CodePoint, Wide, Wtf8, is_surrogate};
    use proptest::prelude::*;

    /// 単位の並び (サロゲートを多めに混ぜる)。
    fn units() -> impl Strategy<Value = Vec<u16>> {
        proptest::collection::vec(prop_oneof![any::<u16>(), 0xD800u16..=0xDFFF, 0u16..0x80], 0..24)
    }

    proptest! {
        #[test]
        fn wide_text_round_trips_through_wtf8(units in units()) {
            let wide = Wide::new(units.clone());
            let name = wide.to_wtf8();
            prop_assert_eq!(name.to_units(), units.clone());
            prop_assert_eq!(name.to_wide(), wide.clone());
            prop_assert_eq!(Wtf8::from_bytes(name.as_bytes().to_vec()), Some(name.clone()));
            prop_assert_eq!(wide.is_empty(), name.is_empty());
            prop_assert_eq!(wide.units(), units.as_slice());
            prop_assert_eq!(wide.into_units(), units);
        }

        #[test]
        fn names_without_lone_surrogates_are_strings(units in units()) {
            let name = Wtf8::from_units(&units);
            // 対になっていないサロゲートを単位の並びから直接数える (WTF-8 を通さない)。
            let mut lone = false;
            let mut rest = units.as_slice();
            while let Some((&unit, tail)) = rest.split_first() {
                rest = tail;
                if (0xD800..0xDC00).contains(&unit)
                    && let Some((_, after)) = tail.split_first().filter(|(next, _)| (0xDC00..0xE000).contains(*next))
                {
                    rest = after;
                    continue;
                }
                lone |= (0xD800..0xE000).contains(&unit);
            }
            match name.as_str() {
                Some(text) => {
                    prop_assert!(!lone);
                    prop_assert_eq!(text.encode_utf16().collect::<Vec<u16>>(), units.clone());
                    prop_assert_eq!(Wtf8::from(text), name.clone());
                }
                None => prop_assert!(lone),
            }
        }

        #[test]
        fn mapping_units_is_mapping_the_unit_sequence(units in units()) {
            // 写す関数は固定の表と、サロゲートを作りうる関数 (写した後で組になる場合も確かめる)。
            fn swap(unit: u16) -> u16 {
                match unit {
                    0x0041 => 0xD800,
                    0x0042 => 0xDC00,
                    0xD800..=0xDFFF => 0x0058,
                    other => other.wrapping_add(1),
                }
            }
            let name = Wtf8::from_units(&units);
            let mapped: Vec<u16> = units.iter().map(|&unit| swap(unit)).collect();
            prop_assert_eq!(name.map_units(swap), Wtf8::from_units(&mapped));
            prop_assert_eq!(name.map_units(std::convert::identity), name.clone());
        }

        #[test]
        fn only_wtf8_bytes_are_names(bytes in proptest::collection::vec(any::<u8>(), 0..16)) {
            // WTF-8 の名前はちょうど、何かの単位の並びを WTF-8 にしたもの。
            match Wtf8::from_bytes(bytes.clone()) {
                Some(name) => prop_assert_eq!(Wtf8::from_units(&name.to_units()), Wtf8(bytes)),
                None => prop_assert!(std::str::from_utf8(&bytes).is_err()),
            }
        }

        #[test]
        fn order_follows_code_points(a in units(), b in units()) {
            let (x, y) = (Wtf8::from_units(&a), Wtf8::from_units(&b));
            let points = |name: &Wtf8| name.code_points().into_iter().map(|code| match code { CodePoint::Char(c) => u32::from(c), CodePoint::Lone(unit) => u32::from(unit) }).collect::<Vec<u32>>();
            prop_assert_eq!(x.cmp(&y), points(&x).cmp(&points(&y)));
        }
    }

    #[test]
    fn code_points_follow_the_units() {
        let name = Wtf8::from_units(&[0x41, 0xD800, 0xD83D, 0xDE00, 0xDC00, 0xD800]);
        let codes: Vec<CodePoint> = name.code_points();
        assert_eq!(codes, [CodePoint::Char('A'), CodePoint::Lone(0xD800), CodePoint::Char('😀'), CodePoint::Lone(0xDC00), CodePoint::Lone(0xD800)]);
        assert_eq!(codes.iter().map(|code| code.ascii()).collect::<Vec<_>>(), [Some(b'A'), None, None, None, None]);
        assert_eq!(name.as_bytes(), [0x41, 0xED, 0xA0, 0x80, 0xF0, 0x9F, 0x98, 0x80, 0xED, 0xB0, 0x80, 0xED, 0xA0, 0x80]);
        assert_eq!(format!("{name:?}"), "\"A\\u{d800}😀\\u{dc00}\\u{d800}\"");
        assert!(is_surrogate(0xD800) && is_surrogate(0xDFFF) && !is_surrogate(0xD7FF) && !is_surrogate(0xE000));
        // 対になるサロゲートを別々の 3 バイトで書いた並びは WTF-8 でない (同じ単位の並びが二つの綴りを持たない)。
        assert_eq!(Wtf8::from_bytes(vec![0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]), None);
        // 逆の順 (下位の後の上位) は対にならないので名前。
        assert!(Wtf8::from_bytes(vec![0xED, 0xB8, 0x80, 0xED, 0xA0, 0xBD]).is_some());
    }

    #[test]
    fn ascii_wide_text_is_only_ascii() {
        assert_eq!(Wide::new(vec![0x61, 0x5C, 0x7F]).ascii(), Some(vec![0x61, 0x5C, 0x7F]));
        assert_eq!(Wide::new(vec![0x61, 0x80]).ascii(), None);
        assert_eq!(Wide::new(vec![0x61, 0xD800]).ascii(), None);
    }
}
