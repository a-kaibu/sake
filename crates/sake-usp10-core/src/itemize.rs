//! 文字列の区切り (ScriptItemize)。
//!
//! 答えは Windows 実機 (guest/uspitem.golden) で測った。

use sake_num::{Absent, OrAbsent as _};
use crate::kinds::{Kind, Way, kind_of};
use crate::level::{DIGITS, after_letters, numeric};

/// 空白の文字の種類の番号。
pub const SPACE: u8 = 1;
/// 制御文字の種類の番号。並びの終わりの SCRIPT_ITEM もこの番号。
pub const CONTROL: u8 = 0x17;
/// 改行しない空白。
const NO_BREAK_SPACE: u16 = 0xA0;
/// 全角の空白。
const IDEOGRAPHIC_SPACE: u16 = 0x3000;

/// 数字の扱いを決めた印 (SCRIPT_STATE の fDigitSubstitute)。
pub const SUBSTITUTE: u16 = 0x100;
/// 数字が前の文字の書き方に従う印 (SCRIPT_CONTROL の fContextDigits)。
pub const CONTEXTUAL: u32 = 0x1_0000;
/// 欧文の数字の種類の番号。
const DIGIT: u8 = 4;
/// 前の文字の書き方に従う数字の種類の番号。
const LOCAL_DIGIT: u8 = 6;

/// 区切った一つの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// 最初の文字の番号。
    pub at: usize,
    /// 文字の種類の番号。
    pub script: u8,
    /// uBidiLevel。
    pub level: u16,
}

/// 区切り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 文字の種類だけで区切る。
    Plain,
    /// 数字の並びを別の uBidiLevel の部分にする。`contextual` なら、数字は前の文字の書き方に従う。
    Directed {
        /// fContextDigits。
        contextual: bool,
    },
}

/// 並びの `at` 番目が、前の部分に続く空白か。
///
/// # 契約
/// - 後: 空白と、空白か U+3000 か一つだけの U+00A0 の直後の U+3000 と、空白か U+3000 の直後の一つだけの U+00A0 は真 @test(spaces_join_the_part_before_them) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と文字はどの値でも (並びの外は無い文字)
#[flux_rs::spec(fn(&[u16], &[Kind], usize) -> bool)]
fn is_trailing(units: &[u16], kinds: &[Kind], at: usize) -> bool {
    let is = |place: Option<usize>, unit: u16| place.and_then(|place| units.get(place)) == Some(&unit);
    let is_space = |place: Option<usize>| place.and_then(|place| kinds.get(place)).is_some_and(|kind| kind.script == SPACE);
    let (before, second) = (at.checked_sub(1), at.checked_sub(2));
    let after_blank = is_space(before) || is(before, IDEOGRAPHIC_SPACE);
    if is(Some(at), IDEOGRAPHIC_SPACE) {
        return after_blank || is(before, NO_BREAK_SPACE) && !is(second, NO_BREAK_SPACE);
    }
    is_space(Some(at)) || is(Some(at), NO_BREAK_SPACE) && after_blank && !is(at.checked_add(1), NO_BREAK_SPACE)
}

/// 制御文字と数字の並びを含まない切れ端 `units` を、文字の種類で区切る。
///
/// # 契約
/// - 後: 同じ種類の文字の続く部分ごとに、`start` から数えた番号の一つ。先頭の空白は `leading` か、`None` なら次の文字の部分に入り、文字が無ければ自分の種類 @test(spaces_join_the_part_before_them) @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: items
///
/// 篩型で絞らない: 文字はどの値でも (並びを見るだけ)
#[flux_rs::spec(fn(&mut Vec<Item>, usize, &[u16], &[Kind], Option<u8>))]
fn divide_plain(items: &mut Vec<Item>, start: usize, units: &[u16], kinds: &[Kind], leading: Option<u8>) {
    let mut own: Vec<Option<u8>> = Vec::with_capacity(units.len());
    for (at, kind) in kinds.iter().enumerate() {
        own.push(if is_trailing(units, kinds, at) { None } else { Some(kind.script) });
    }
    let mut last = leading.or(own.iter().copied().flatten().next()).absent(Absent::NotFound, SPACE);
    for (at, script) in own.iter().enumerate() {
        let script = script.absent(Absent::Declined, last);
        if at == 0 || script != last {
            items.push(Item { at: start.saturating_add(at), script, level: 0 });
        }
        last = script;
    }
}

/// 数字の並びを、数字の種類で区切る。
///
/// # 契約
/// - 後: 同じ種類の数字の続く部分ごとに一つ。数字の間の記号は前の数字の部分に入り、数字の前の記号は欧文の数字の種類。`local` の文字の欧文の数字は、前の文字の書き方に従う数字の種類になる @test(digits_make_their_own_parts) @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: items
///
/// 篩型で絞らない: 文字はどの値でも (並びを見るだけ)
#[flux_rs::spec(fn(&mut Vec<Item>, usize, &[Kind], &[bool]))]
fn divide_digits(items: &mut Vec<Item>, start: usize, kinds: &[Kind], local: &[bool]) {
    let mut last: Option<u8> = None;
    for (at, (kind, local)) in kinds.iter().zip(local).enumerate() {
        let plain = if *local { LOCAL_DIGIT } else { DIGIT };
        let script = if kind.way != Way::Digit {
            last.absent(Absent::Unset, plain)
        } else if kind.script == DIGIT {
            plain
        } else {
            kind.script
        };
        if last != Some(script) {
            items.push(Item { at: start.saturating_add(at), script, level: DIGITS });
        }
        last = Some(script);
    }
}

/// 文字列の一文字の入る切れ端の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stretch {
    /// 制御文字。
    Control,
    /// 数字の並び。
    Digits,
    /// 他の文字。
    Text,
}

/// 文字列 `units` を区切る。
///
/// # 契約
/// - 拒む: 測っていない文字を含めば `None`
/// - 後: 制御文字は一文字ずつ分けるが、見えない制御文字の並びは一つにする。[`Mode::Directed`] なら数字の並びを [`divide_digits`] で、残りを [`divide_plain`] で区切る。制御文字の直後の空白は、[`Mode::Plain`] なら空白だけの部分になる @test(spaces_join_the_part_before_them) @test(digits_make_their_own_parts) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16], Mode) -> Option<Vec<Item>>)]
pub fn divided(units: &[u16], mode: Mode) -> Option<Vec<Item>> {
    let kinds = kinds_of(units)?;
    let numeric = if mode == Mode::Plain { vec![false; kinds.len()] } else { numeric(&kinds) };
    let local = if mode == (Mode::Directed { contextual: true }) { after_letters(&kinds) } else { vec![false; kinds.len()] };
    let stretches: Vec<Stretch> = kinds.iter().zip(&numeric).map(|(kind, numeric)| if kind.script == CONTROL { Stretch::Control } else if *numeric { Stretch::Digits } else { Stretch::Text }).collect();
    let mut items: Vec<Item> = Vec::new();
    let mut start = 0usize;
    let mut rest = stretches.as_slice();
    while let Some((first, tail)) = rest.split_first() {
        let len = tail.iter().take_while(|kind| *kind == first).count().checked_add(1)?;
        let end = start.checked_add(len)?;
        let part = kinds.get(start..end)?;
        match first {
            Stretch::Digits => divide_digits(&mut items, start, part, local.get(start..end)?),
            Stretch::Text => {
                let leading = (mode == Mode::Plain && start != 0).then_some(SPACE);
                divide_plain(&mut items, start, units.get(start..end)?, part, leading);
            }
            Stretch::Control => {
                let mut before: Option<Way> = None;
                for (at, kind) in part.iter().enumerate() {
                    if kind.way != Way::Silent || before != Some(Way::Silent) {
                        items.push(Item { at: start.checked_add(at)?, script: CONTROL, level: 0 });
                    }
                    before = Some(kind.way);
                }
            }
        }
        start = end;
        rest = rest.get(len..)?;
    }
    Some(items)
}

/// 文字ごとの種類。
///
/// # 契約
/// - 拒む: 測っていない文字を含めば `None`
/// - 後: 文字の順の種類 @test(spaces_join_the_part_before_them)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<Kind>>)]
fn kinds_of(units: &[u16]) -> Option<Vec<Kind>> {
    let mut kinds = Vec::with_capacity(units.len());
    for unit in units {
        kinds.push(kind_of(*unit)?);
    }
    Some(kinds)
}

/// 文字列 `units` に、SCRIPT_CONTROL の語 `control` と SCRIPT_STATE の語 `state` を渡したときの区切り方。
///
/// # 契約
/// - 後: 数字の扱いを決めた印があるか、制御文字があれば [`Mode::Directed`]、他は [`Mode::Plain`] @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字と語はどの値でも (ビットを見るだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16], u32, u16) -> Mode)]
pub fn mode_of(units: &[u16], control: u32, state: u16) -> Mode {
    let controlled = units.iter().any(|unit| kind_of(*unit).is_some_and(|kind| kind.script == CONTROL));
    if state != 0 || controlled { Mode::Directed { contextual: control & CONTEXTUAL != 0 && state != 0 } } else { Mode::Plain }
}

/// 渡された SCRIPT_ITEM の部屋の数が、足りるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// 足りない。
    Short,
    /// Windows の内部の途中の区切りの数で決まる。
    Undecided,
    /// 足りる。
    Enough,
}

/// 区切る文字列の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pieces {
    /// 区切りの数。
    pub items: u32,
    /// 文字の数。
    pub chars: u32,
}

/// `pieces` の文字列を区切って、終わりの一つと共に `room` 個の部屋へ書けるか。
///
/// # 契約
/// - 後: 区切りの数までは足りず、文字の数までは決められず、文字の数より多ければ足りる @kani(usp10_item_room) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Pieces, u32) -> Room)]
pub const fn room_for(pieces: Pieces, room: u32) -> Room {
    let Pieces { items, chars } = pieces;
    if room <= items {
        Room::Short
    } else if room <= chars {
        Room::Undecided
    } else {
        Room::Enough
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
