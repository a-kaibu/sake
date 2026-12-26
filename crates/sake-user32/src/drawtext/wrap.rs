//! 長方形の幅で折り返す字の並びの大きさ (DT_WORDBREAK)。
//!
//! 808 の日本語版 Windows (guest/wraptext.ja-golden: 22 の文、二つの書体、幅 1 から 500) で測った規則:
//! - 折り返せるのは塊の境。空白とタブは一文字で一つの塊、全角の文字は一文字で一つの塊で、行の頭に来られない文字 (、。」）！？,.) など) が
//!   続けば一つだけ取り込む。他の文字 (ASCII と半角カナ) は、空白か全角の文字まで続けて一つの塊 (行の頭に来られない文字も取り込まない)。
//! - 使う幅は、長方形の幅と、空白を除いた一番広い塊の広い方。
//! - 入るだけ詰め、折り返した所の空白かタブは一つだけ消える。残りは次の行の頭に来る。

use sake_num::{Absent, OrAbsent};
use crate::cases::User32Case;

/// 折り返しから見た文字の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    /// 空白かタブ。
    Blank,
    /// 続けて一つの塊になる文字。
    Word,
    /// [`Class::Word`] で、行の頭に来られない文字。
    WordEnd,
    /// 全角の文字。
    Wide,
    /// [`Class::Wide`] で、行の頭に来られない文字。
    WideEnd,
}

/// 文字 `letter` の種類。
///
/// # 契約
/// - 拒む: 折り返しを測っていない文字は UnmeasuredWrapLetter
/// - 後: 空白は `Blank`、ASCII と半角カナと度の印は `Word` か `WordEnd`、かなと漢字と全角の記号は `Wide` か `WideEnd` @kani(user_wrap_class) @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> Result<Class, User32Case>)]
pub(super) const fn class_of(letter: u16) -> Result<Class, User32Case> {
    Ok(match letter {
        0x20 => Class::Blank,
        // ! % ) , . : ; ? ] } °
        0x21 | 0x25 | 0x29 | 0x2C | 0x2E | 0x3A | 0x3B | 0x3F | 0x5D | 0x7D | 0xB0 => Class::WordEnd,
        // " $ & ' ( - [ \ {
        0x22 | 0x24 | 0x26 | 0x27 | 0x28 | 0x2D | 0x5B | 0x5C | 0x7B
        // 数字・英字・半角カナ
        | 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0xFF61..=0xFF9F => Class::Word,
        // ‘ ’ ” ′ ″ ℃ 、 。 々 〉 》 」 』 】 〕 ゛ ゜
        0x2018 | 0x2019 | 0x201D | 0x2032 | 0x2033 | 0x2103 | 0x3001 | 0x3002 | 0x3005 | 0x3009 | 0x300B | 0x300D | 0x300F | 0x3011 | 0x3015 | 0x309B | 0x309C
        // ！ ％ ） ， ． ： ； ？ ］ ｝ ～ ￡ ￥
        | 0xFF01 | 0xFF05 | 0xFF09 | 0xFF0C | 0xFF0E | 0xFF1A | 0xFF1B | 0xFF1F | 0xFF3D | 0xFF5D | 0xFF5E | 0xFFE1 | 0xFFE5 => Class::WideEnd,
        // “ 全角の空白 〈 《 「 『 【 〔 ＄ （ ［ ｛
        0x201C | 0x3000 | 0x3008 | 0x300A | 0x300C | 0x300E | 0x3010 | 0x3014 | 0xFF04 | 0xFF08 | 0xFF3B | 0xFF5B
        // かなと漢字
        | 0x3041..=0x3093 | 0x309D | 0x309E | 0x30A1..=0x30F6 | 0x30FB..=0x30FE | 0x4E00..=0x9FFF => Class::Wide,
        _ => return Err(User32Case::UnmeasuredWrapLetter),
    })
}

/// 塊の作りかけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    /// 次の文字は必ず新しい塊を始める。
    Nothing,
    /// [`Class::Word`] の続く塊。
    Word,
    /// 行の頭に来られない文字を一つ取り込める全角の塊。
    Wide,
}

/// 作りかけ `open` の次に種類 `class` の文字が来たとき、その文字が新しい塊を始めるかと、次の作りかけ。
///
/// # 契約
/// - 後: 塊に入るのは、`Word` の次の `Word`・`WordEnd` と、`Wide` の次の `WordEnd`・`WideEnd` だけ。空白の後と、一つ取り込んだ後は必ず始まる @kani(user_wrap_unit)
#[flux_rs::spec(fn(Open, Class) -> (bool, Open))]
const fn joined(open: Open, class: Class) -> (bool, Open) {
    match (open, class) {
        (_, Class::Blank) => (true, Open::Nothing),
        (Open::Wide, Class::WordEnd | Class::WideEnd) => (false, Open::Nothing),
        (Open::Word, Class::Word | Class::WordEnd) => (false, Open::Word),
        (Open::Nothing | Open::Wide, Class::Word) | (Open::Nothing, Class::WordEnd) => (true, Open::Word),
        (_, Class::Wide | Class::WideEnd) => (true, Open::Wide),
    }
}

/// 並びの一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Glyph {
    /// 行の終わり。
    Break,
    /// タブ。
    Tab,
    /// 幅と種類を持つ文字。
    Letter(i32, Class),
}

/// 塊の頭の印を付けた、行の中の一つ分。
#[derive(Clone, Copy, Debug)]
struct Placed {
    /// 幅。タブなら `None`。
    width: Option<i32>,
    /// 空白かタブか。
    blank: bool,
    /// 塊の頭か。
    starts: bool,
}

/// 折り返した行の数と、一番長い行の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wrapped {
    /// 行の数。
    pub lines: i32,
    /// 一番長い行の幅。
    pub width: i32,
}

/// 並び `glyphs` を幅 `width` で折り返した大きさ。`step` はタブの間隔。
///
/// # 契約
/// - 拒む: [`rows`] の拒むもの、32 ビットに収まらない行の数は DrawTextTooLong
/// - 後: 行の数 (空の行も数える) と一番長い行の幅 @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 並びと幅はどの値でも (溢れは断る)
#[flux_rs::spec(fn(&[Glyph], i32, i32) -> Result<Wrapped, User32Case>)]
pub(super) fn wrapped(glyphs: &[Glyph], width: i32, step: i32) -> Result<Wrapped, User32Case> {
    let mut found = Wrapped { lines: 0, width: 0 };
    rows(glyphs, width, step, |_, _, across| {
        found.lines = found.lines.checked_add(1).ok_or(User32Case::DrawTextTooLong)?;
        found.width = found.width.max(across);
        Ok(())
    })?;
    Ok(found)
}

/// 並び `glyphs` を幅 `width` で折り返し、行ごとに `row` へ、行の頭の一つ分の番号・行の一つ分の数・行の幅を渡す。`step` はタブの間隔。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない大きさは DrawTextTooLong、行の頭の空白かタブが使う幅に入らなければ UnmeasuredWrapBlank、`row` の拒むもの
/// - 後: このファイルの頭の規則の行 (空の行も) を上から順に渡す @test(sake::wizard wraptext_matches_japanese_windows) @test(sake::wizard wizpaint_matches_japanese_windows)
///
/// 篩型で絞らない: 並びと幅はどの値でも (溢れは断る)
#[flux_rs::spec(fn(&[Glyph], i32, i32, F) -> Result<(), User32Case>)]
pub(super) fn rows<F: FnMut(usize, usize, i32) -> Result<(), User32Case>>(glyphs: &[Glyph], width: i32, step: i32, mut row: F) -> Result<(), User32Case> {
    let mut placed = Vec::with_capacity(glyphs.len());
    let (mut open, mut unit, mut most) = (Open::Nothing, 0i32, width);
    for &glyph in glyphs {
        let (wide, class) = match glyph {
            Glyph::Break => {
                placed.push(None);
                open = Open::Nothing;
                continue;
            }
            Glyph::Tab => (None, Class::Blank),
            Glyph::Letter(wide, class) => (Some(wide), class),
        };
        let (starts, next) = joined(open, class);
        open = next;
        let blank = class == Class::Blank;
        placed.push(Some(Placed { width: wide, blank, starts }));
        if !blank {
            unit = if starts { 0 } else { unit }.checked_add(wide.absent(Absent::NotFound, 0)).ok_or(User32Case::DrawTextTooLong)?;
            most = most.max(unit);
        }
    }
    let mut head = 0usize;
    for line in placed.split(Option::is_none) {
        let mut rest = line;
        loop {
            let (taken, across) = fitting(rest, most, step)?;
            row(head, taken, across)?;
            head = head.saturating_add(taken);
            rest = rest.get(taken..).absent_default(Absent::PastEnd);
            if rest.first().copied().flatten().is_some_and(|placed| placed.blank) {
                rest = rest.get(1..).absent_default(Absent::PastEnd);
                head = head.saturating_add(1);
            }
            if rest.is_empty() {
                break;
            }
        }
        // 行の終わりの分。
        head = head.saturating_add(1);
    }
    Ok(())
}

/// 行の終わりを含まない `rest` の頭から、幅 `most` に入るだけの塊の、一つ分の数と幅。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない大きさは DrawTextTooLong、空でない `rest` の一つ目の塊が入らなければ UnmeasuredWrapBlank
/// - 後: 空でなければ一つ分以上 @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 並びと幅はどの値でも (溢れは断る)
#[flux_rs::spec(fn(&[Option<Placed>], i32, i32) -> Result<(usize, i32), User32Case>)]
fn fitting(rest: &[Option<Placed>], most: i32, step: i32) -> Result<(usize, i32), User32Case> {
    let (mut best, mut across) = ((0usize, 0i32), 0i32);
    for (at, placed) in rest.iter().flatten().enumerate() {
        if placed.starts {
            best = (at, across);
        }
        let next = match placed.width {
            Some(width) => across.checked_add(width),
            None => super::tab_stop(across, step),
        };
        across = next.ok_or(User32Case::DrawTextTooLong)?;
        if across > most {
            return if best.0 == 0 { Err(User32Case::UnmeasuredWrapBlank) } else { Ok(best) };
        }
    }
    Ok((rest.len(), across))
}

#[cfg(kani)]
mod proofs;
