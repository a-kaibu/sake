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
//! `String::from_utf16`・`from_utf16_lossy`・`char::decode_utf16` は clippy.toml が禁じる。単位を一つずつ `char::from_u32` で
//! 文字にすることもしない (対のサロゲートが壊れる)。

use sake_save::Save;
use std::fmt;
mod wide;
pub use wide::Wide;
mod surrogates;
use surrogates::{HIGH, LOW, Joined, next_code, decode};
pub use surrogates::is_surrogate;
mod convert;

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
    #[must_use]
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
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
#[save(valid = |name: &Wtf8| wtf8(&name.0))]
pub struct Wtf8(Bytes);

/// 名前のバイトの置き場。よくある長さの名前の部分は置き場を確保しない。
type Bytes = smallvec::SmallVec<[u8; 22]>;

/// バイトの並びが WTF-8 か。
fn wtf8(mut rest: &[u8]) -> bool {
    let mut after_high = false;
    while !rest.is_empty() {
        let Some((code, next)) = decode(rest) else { return false };
        let unit = u16::try_from(code).ok();
        if after_high && unit.is_some_and(|unit| LOW.contains(&unit)) {
            return false;
        }
        after_high = unit.is_some_and(|unit| HIGH.contains(&unit));
        rest = next;
    }
    true
}

impl Wtf8 {
    /// UTF-16 の単位の並びを WTF-8 にする (損なわない)。
    ///
    /// # 契約
    /// - 後: 対になったサロゲートは一つの符号点に、対になっていないサロゲートはそのまま 3 バイトにした WTF-8。[`Wtf8::to_units`] で `units` に戻る @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub fn from_units(units: &[u16]) -> Wtf8 {
        let mut out = Joined { bytes: Bytes::with_capacity(units.len()), high: None };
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
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Wtf8> {
        if wtf8(&bytes) { Some(Wtf8(Bytes::from_vec(bytes))) } else { None }
    }

    /// バイトの並び。
    ///
    /// # 契約
    /// - 後: WTF-8 のバイトの並び @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// サロゲートを含まなければ、その文字列 (写さない)。
    ///
    /// # 契約
    /// - 拒む: 対になっていないサロゲートを含めば `None`
    /// - 後: 同じバイトの文字列 @test(names_without_lone_surrogates_are_strings)
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: バイトが一つも無ければ真 @test(wide_text_round_trips_through_wtf8)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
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
                Some(name) => prop_assert_eq!(Wtf8::from_units(&name.to_units()), Wtf8(bytes.into())),
                None => prop_assert!(std::str::from_utf8(&bytes).is_err()),
            }
        }

        #[test]
        fn ascii_and_units_of_each_code_point_follow_the_units(units in units()) {
            let wide = Wide::new(units.clone());
            let bytes: Option<Vec<u8>> = units.iter().map(|&unit| (unit < 0x80).then(|| unit.to_le_bytes()[0])).collect();
            prop_assert_eq!(wide.ascii(), bytes);
            let mut pushed = Vec::new();
            for code in wide.to_wtf8().code_points() {
                let before = pushed.len();
                code.push_units(&mut pushed);
                let ascii = pushed.get(before).copied().filter(|&unit| unit < 0x80);
                prop_assert_eq!(code.ascii().map(u16::from), ascii);
            }
            prop_assert_eq!(pushed, units);
        }

        #[test]
        fn reading_without_a_list_agrees_with_the_lists(units in units()) {
            let name = Wtf8::from_units(&units);
            prop_assert_eq!(name.codes().collect::<Vec<_>>(), name.code_points());
            prop_assert_eq!(name.units_len(), units.len());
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
        assert_eq!(codes, name.codes().collect::<Vec<_>>());
        assert_eq!(name.units_len(), name.to_units().len());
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
