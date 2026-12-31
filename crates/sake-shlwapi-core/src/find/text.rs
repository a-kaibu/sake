//! 文字列を字に分けて、部分文字列を探す計算。比べ方の表は測った出力 (guest/) から作る (build/fold.rs)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::{CodePage, cp932::{self, Invalid}, western::western_unit};
use sake_num::{Absent, OrAbsent};

use super::{Before, First, Letter, Weight, before, begins, begins_alone, begun, mark_group};
mod table;
use self::table::*;


/// 分けた字: 初めの位置 (族の単位の数) と、比べる UTF-16 の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 初めの位置。
    pub at: usize,
    /// 書いた字 ([`Letter::code`])。
    pub code: u16,
    /// UTF-16 の単位。
    pub unit: u16,
    /// 2 バイトの字の先頭のバイトだけの単位 (他の字は `unit`)。
    pub head: u16,
    /// 2 バイトの字か。
    pub pair: bool,
}

/// バイトの列を既定の ANSI コードページの字に分ける。
///
/// # 契約
/// - 拒む: 932 の先頭のバイトの後ろに 0x40 より小さいバイトがあれば (一つの字にならない列、測っていない) `None`
/// - 後: 932 は先頭のバイトと次のバイトで一つの字 (終わりの先頭のバイトは一つで)、他は一バイトずつ。単位は変換できない列を U+30FB に置き換える MultiByteToWideChar の答え @test(the_rules_match_the_windows_grids)
#[must_use]
pub fn pieces_of_bytes(bytes: &[u8], code_page: CodePage) -> Option<Vec<Piece>> {
    let mut pieces = Vec::with_capacity(bytes.len());
    let mut at = 0usize;
    while let Some(&first) = bytes.get(at) {
        let next = at.saturating_add(1);
        let trail = match code_page {
            CodePage::Japanese if cp932::is_lead(first) => bytes.get(next).copied(),
            CodePage::Japanese | CodePage::Western => None,
        };
        let head = match code_page {
            CodePage::Western => western_unit(first),
            CodePage::Japanese => cp932::decode_one(first, &[], Invalid::Replace).ok()?.0,
        };
        let (code, unit, after) = match trail {
            None => (u16::from(first), head, next),
            Some(trail) if trail < 0x40 => return None,
            Some(trail) => (u16::from_be_bytes([first, trail]), cp932::decode_one(first, &[trail], Invalid::Replace).ok()?.0, next.saturating_add(1)),
        };
        pieces.push(Piece { at, code, unit, head, pair: trail.is_some() });
        at = after;
    }
    Some(pieces)
}

/// 単位の列を字に分ける。
///
/// # 契約
/// - 後: 一単位が一つの字 @test(the_rules_match_the_windows_grids)
#[must_use]
pub fn pieces_of_units(units: &[u16]) -> Vec<Piece> {
    units.iter().enumerate().map(|(at, &unit)| Piece { at, code: unit, unit, head: unit, pair: false }).collect()
}

/// 探した答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// 見つかった位置 (族の単位の数)。
    At(usize),
    /// 無い。
    Missing,
    /// 答えが測っていない重みで決まる。
    Unmeasured,
}

/// 字の列を比べる字にする。
///
/// # 契約
/// - 後: 一字ずつの [`letter`] @test(the_rules_match_the_windows_grids)
fn letters(pieces: &[Piece], locale: CodePage, first: First) -> Vec<Letter> {
    pieces.iter().map(|piece| letter(locale, first, piece.code, piece.unit)).collect()
}

/// 字の列の長さ (族の単位の数)。
///
/// # 契約
/// - 後: 終わりの字の初めの位置と幅の和 (2 バイトの字は 2) @kani(find_window_lengths)
fn units_of(pieces: &[Piece]) -> usize {
    pieces.last().map(|piece| piece.at.saturating_add(piece.width())).absent(Absent::Empty, 0)
}

impl Piece {
    /// 字の幅 (族の単位の数)。
    ///
    /// # 契約
    /// - 後: 先頭のバイトを上に置いた 2 バイトの字は 2、他は 1 @kani(find_window_lengths)
    const fn width(self) -> usize {
        if self.pair { 2 } else { 1 }
    }
}

/// `text` の `index` 番目の字からの列が `sought` と同じか。`sought` の長さ `len` (族の単位の数) で切った列を比べる。
///
/// A の StrStrI と StrRStrI は、探す側のバイトの数で切った列を比べるので、2 バイトの字の途中で切れることがある (932 の
/// `a%83a` の中の `a%83` は 0 で見つかる。guest/strgrid.ja-golden の sa33)。
///
/// # 契約
/// - 拒む: 答えが測っていない重みで決まるなら `None`
/// - 後: 初めの字が違えば偽。他は、切った列 (途中で切れた字は先頭のバイトだけの字) の [`begins`] @test(the_rules_match_the_windows_grids)
fn begins_at(text: &[Piece], index: usize, sought: &[Letter], len: usize, first: First, locale: CodePage) -> Option<bool> {
    let rest = text.get(index..).absent_default(Absent::PastEnd);
    let (Some(head), Some(wanted)) = (rest.first(), sought.first()) else { return Some(sought.is_empty()) };
    if !begun(letter(locale, first, head.code, head.unit), *wanted, first) {
        return Some(false);
    }
    let end = head.at.saturating_add(len);
    let mut window = Vec::with_capacity(sought.len());
    for piece in rest {
        let left = end.saturating_sub(piece.at);
        if left == 0 {
            break;
        }
        window.push(if left < piece.width() { letter(locale, first, piece.code >> 8, piece.head) } else { letter(locale, first, piece.code, piece.unit) });
    }
    begins(&window, sought, first)
}

/// `text` の中の、`wanted` と同じ初めの列の位置 (`first` の [`First::Class`] は StrStrI、[`First::Unit`] は StrStrW)。
///
/// # 契約
/// - 後: 空の `wanted` は、StrStrI なら初めの無視される字の位置 (無ければ無い)、StrStr なら無い。他は [`begins`] が真の最も前の位置で、それより前に決まらない所があれば `Unmeasured` @test(the_rules_match_the_windows_grids)
#[must_use]
pub fn find_first(text: &[Piece], wanted: &[Piece], first: First, locale: CodePage) -> Found {
    if wanted.is_empty() && first == First::Unit {
        return Found::Missing;
    }
    let sought = letters(wanted, locale, first);
    let len = units_of(wanted);
    for (index, piece) in text.iter().enumerate() {
        let hit = if sought.is_empty() {
            Some(weight(locale, piece.unit) == Weight::Ignored)
        } else {
            begins_at(text, index, &sought, len, first, locale)
        };
        match hit {
            Some(true) => return Found::At(piece.at),
            Some(false) => {}
            None => return Found::Unmeasured,
        }
    }
    Found::Missing
}

/// `text` の中の、一字ずつ単独で比べて `wanted` と同じ初めの列の位置 (StrStrA) と、並べ方で字を比べたか。
///
/// # 契約
/// - 後: 空の `wanted` は無い。他は [`begins_alone`] が真の最も前の位置。そこまでに並べ方で比べた組があれば二つ目が真 @test(the_rules_match_the_windows_grids) @test(sake::guests japan::strfirstt::the_japanese_host_matches_windows)
#[must_use]
pub fn find_alone(text: &[Piece], wanted: &[Piece], locale: CodePage) -> (Found, bool) {
    if wanted.is_empty() {
        return (Found::Missing, false);
    }
    let letters_of_text = letters(text, locale, First::Unit);
    let sought = letters(wanted, locale, First::Unit);
    let mut sorted = false;
    for (index, piece) in text.iter().enumerate() {
        let answer = begins_alone(letters_of_text.get(index..).absent_default(Absent::PastEnd), &sought);
        sorted |= answer.sorted;
        if answer.same {
            return (Found::At(piece.at), sorted);
        }
    }
    (Found::Missing, sorted)
}

/// `text` の中の、位置 `last` (族の単位の数、`None` は終わり) より前から始まり、大小を区別せずに `wanted` と同じ最後の列の位置
/// (StrRStrI)。
///
/// # 契約
/// - 後: 空の `wanted` は無い。他は [`begins`] が真の最も後ろの位置で、それより後ろに決まらない所があれば `Unmeasured` @test(the_rules_match_the_windows_grids)
#[must_use]
pub fn find_last(text: &[Piece], last: Option<usize>, wanted: &[Piece], locale: CodePage) -> Found {
    if wanted.is_empty() {
        return Found::Missing;
    }
    let sought = letters(wanted, locale, First::Class);
    let len = units_of(wanted);
    for (index, piece) in text.iter().enumerate().rev() {
        if last.is_some_and(|last| piece.at >= last) {
            continue;
        }
        match begins_at(text, index, &sought, len, First::Class, locale) {
            Some(true) => return Found::At(piece.at),
            Some(false) => {}
            None => return Found::Unmeasured,
        }
    }
    Found::Missing
}

/// 番地 `text` からの、`family` の `len` 単位の文字列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 文字列の初めの番地。
    pub text: u32,
    /// 族。
    pub family: Encoding,
    /// 長さ (族の単位の数)。
    pub len: usize,
}

impl Extent {
    /// 終わりの引数 `last` の、文字列の初めからの位置 (族の単位の数)。
    ///
    /// # 契約
    /// - 拒む: 文字列の初めより前か、終わりより後ろか、単位の途中のアドレス (測っていない) は `None`
    /// - 後: 単位の数の位置 @kani(find_last_offsets)
    #[must_use]
    pub fn offset(self, last: u32) -> Option<usize> {
        let bytes = usize::try_from(last.checked_sub(self.text)?).ok()?;
        let units = match self.family {
            Encoding::Wide if bytes & 1 != 0 => return None,
            Encoding::Wide => bytes >> 1,
            Encoding::Ansi => bytes,
        };
        (units <= self.len).then_some(units)
    }
}
