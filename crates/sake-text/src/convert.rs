//! WTF-8 の文字列の、ほかの形との行き来。

use super::*;

impl Wtf8 {
    /// 符号点の並び。
    ///
    /// # 契約
    /// - 後: 前から順の符号点 (スカラー値か対になっていないサロゲート) @test(code_points_follow_the_units)
    #[must_use]
    pub fn code_points(&self) -> Vec<CodePoint> {
        let mut codes = Vec::with_capacity(self.0.len());
        codes.extend(self.codes());
        codes
    }

    /// 符号点を前から順に読む (並びを作らない)。
    ///
    /// # 契約
    /// - 後: [`Wtf8::code_points`] と同じ符号点を同じ順で返す @test(code_points_follow_the_units)
    pub fn codes(&self) -> impl Iterator<Item = CodePoint> + '_ {
        let mut rest = self.0.as_slice();
        core::iter::from_fn(move || {
            let (code, after) = next_code(rest)?;
            rest = after;
            Some(code)
        })
    }

    /// UTF-16 にしたときの単位の数 (単位の並びを作らずに数える)。
    ///
    /// # 契約
    /// - 後: `to_units().len()` と同じ @test(code_points_follow_the_units)
    #[must_use]
    pub fn units_len(&self) -> usize {
        // 先頭のバイトごとに一単位、4 バイトの形 (補助面) は組の二単位。
        self.0.iter().map(|byte| match byte {
            0x80..=0xBF => 0,
            0xF0..=0xFF => 2,
            _ => 1,
        }).fold(0, usize::saturating_add)
    }

    /// 各々の UTF-16 の単位を `map` で写した名前。`Wtf8::from_units` に写した単位の並びを渡したのと同じ名前を、
    /// 単位の並びを作らずに一度の確保で作る (名前の照合の度に呼ぶので)。
    ///
    /// # 契約
    /// - 後: `Wtf8::from_units(&写した単位の並び)` と同じ名前 (写した後で組になるサロゲートは組にする) @test(mapping_units_is_mapping_the_unit_sequence)
    #[must_use]
    pub fn map_units(&self, map: fn(u16) -> u16) -> Wtf8 {
        let mut out = Joined { bytes: Bytes::with_capacity(self.0.len()), high: None };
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
    #[must_use]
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
    pub fn to_wide(&self) -> Wide {
        Wide(self.to_units())
    }
}

impl From<&str> for Wtf8 {
    fn from(text: &str) -> Wtf8 {
        Wtf8(Bytes::from_slice(text.as_bytes()))
    }
}

impl From<String> for Wtf8 {
    fn from(text: String) -> Wtf8 {
        Wtf8(Bytes::from_vec(text.into_bytes()))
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
