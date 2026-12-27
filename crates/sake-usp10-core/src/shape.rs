//! 文字をグリフにするときの、文字の種類ごとの扱い (ScriptShape)。
//!
//! 答えは Windows 実機 (guest/uspshape.golden) で測った。

use sake_num::{Absent, OrAbsent as _};
use crate::itemize::{CONTROL, SPACE};
use crate::kinds::Kind;

/// SCRIPT_VISATTR の fClusterStart と、字の後ろの uJustification。
const LETTER: u16 = 0x12;
/// SCRIPT_VISATTR の fClusterStart と、空白の uJustification。
const BLANK: u16 = 0x14;
/// 幅の無い制御文字の SCRIPT_VISATTR ([`BLANK`] と fZeroWidth)。
const HIDDEN: u16 = 0x54;
/// 改ページ。種類は空白だが、制御文字の種類の部分では制御文字として扱う。
const FORM_FEED: u16 = 0x0C;
/// 書体から番号を引いた、制御文字でない字の印。
pub const SHAPED: u16 = 0x100;
/// 幅の無い印。
pub const ZERO_WIDTH: u16 = 0x40;

/// 書体に番号があっても、幅の無い空白として置く制御文字か。
///
/// # 契約
/// - 後: 水平タブ・改行・四つの区切り・C1 制御文字なら真 @test(controls_are_hidden_or_blank)
///
/// 篩型で絞らない: 文字はどの値でも (範囲を見るだけ)
#[flux_rs::spec(fn(u16) -> bool)]
const fn is_hidden(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x0A | 0x1C..=0x1F | 0x80..=0x9F)
}

/// 文字の種類の番号のまま、測った文字をどれも同じグリフにする種類か。
///
/// # 契約
/// - 後: 文字に依らない答えを測った番号なら真 @test(sake::guests uspshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (範囲を見るだけ)
#[flux_rs::spec(fn(u16) -> bool)]
const fn is_simple(script: u16) -> bool {
    matches!(script, 0..=17 | 20..=22 | 25 | 33 | 40 | 45 | 56 | 64 | 67..=71 | 73 | 76 | 80..=82 | 85 | 87..=93)
}

/// 種類 `kind` の文字を、文字の種類 `script` の部分としてグリフにできるか。
///
/// # 契約
/// - 後: 制御文字の種類と文字に依らない答えの種類はいつも真。他は文字の種類が同じなら真 @test(a_part_takes_its_own_script) @test(sake::guests uspshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Kind, u16) -> bool)]
pub fn takes(kind: Kind, script: u16) -> bool {
    script == u16::from(CONTROL) || is_simple(script) || u16::from(kind.script) == script
}

/// 数字の置き換えの文字の種類 (書体が十の数字を持たなければ描けない)。
///
/// # 契約
/// - 後: アラビア数字の置き換えの種類 4 と 6 なら真 @test(a_part_takes_its_own_script) @test(sake::guests uspshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u16) -> bool)]
pub const fn wants_digits(script: u16) -> bool {
    matches!(script, 4 | 6)
}

/// グリフにする文字。
#[derive(Clone, Copy, Debug)]
pub struct Letter {
    /// 文字。
    pub unit: u16,
    /// その文字の種類。
    pub kind: Kind,
}

/// 書体の引いた番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyphs {
    /// 文字の番号。書体が持たなければ `None`。
    pub own: Option<u16>,
    /// 空白の番号。
    pub blank: u16,
}

/// 文字 `letter` の、文字の種類 `script` の部分でのグリフと SCRIPT_VISATTR。番号は `glyphs` から選ぶ。
///
/// # 契約
/// - 後: 制御文字の種類の部分では、[`is_hidden`] の制御文字・書体の持たない復帰・制御文字でない字 (改ページを除く) は空白の番号の幅の無い印、残りは書体の番号 (無ければ 0) の空白の印。他の種類の部分では書体の番号で、空白と改ページだけが空白の印、どれも [`SHAPED`] @test(controls_are_hidden_or_blank) @test(sake::guests uspshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字と番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(Letter, u16, Glyphs) -> (u16, u16))]
pub fn glyph_of(letter: Letter, script: u16, glyphs: Glyphs) -> (u16, u16) {
    let (Letter { unit, kind }, Glyphs { own, blank }) = (letter, glyphs);
    if script != u16::from(CONTROL) {
        (own.absent(Absent::NotFound, 0), SHAPED | if matches!(unit, FORM_FEED | 0x20) { BLANK } else { LETTER })
    } else if kind.script != CONTROL && unit != FORM_FEED || is_hidden(unit) || unit == 0x0D && own.is_none() {
        (blank, HIDDEN)
    } else {
        (own.absent(Absent::NotFound, 0), BLANK)
    }
}

/// グリフの番号の代わりに文字のまま扱う部分の、種類 `kind` の文字の SCRIPT_VISATTR。
///
/// # 契約
/// - 拒む: 制御文字なら `None`
/// - 後: 空白は空白の印、他は字の印 @test(unshaped_units_are_letters_or_blanks) @test(sake::guests uspshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Kind) -> Option<u16>)]
pub fn unshaped_mark(kind: Kind) -> Option<u16> {
    (kind.script != CONTROL).then_some(if kind.script == SPACE { BLANK } else { LETTER })
}

#[cfg(test)]
mod tests;
