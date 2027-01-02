//! 長方形に折り返して描く字の並びの行 (DrawTextA の DT_WORDBREAK)。
//!
//! CI の Windows (コードページ 1252、guest/wrapdraw.golden) で測った規則:
//! - 使う幅は長方形の幅のまま (大きさを測るときと違い、広い語まで広げない)。広い語は一つで一行にする。
//! - 切る描き方では、行の上端が長方形の下より下に出たら、そこから先の行は描かず数えない。下とちょうど同じ上端の行は数える。

use sake_raster::gdi::region::Area;

use super::{Class, Glyph, rows_within};
use crate::drawtext::{Align, Laid, Line, Lines, Refusal, TabStep};

/// 幅と種類の決まった一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// 行の終わり。
    Break,
    /// タブ。
    Tab,
    /// 幅の無い下線の印。
    Mark,
    /// DT_EXPANDTABS の無いタブ。折り返せる幅の無い空白 (guest/wrapdraw.golden の bare)。
    Gap,
    /// 文字と幅と種類。
    Letter {
        /// 文字。
        letter: u16,
        /// 幅。
        width: i32,
        /// 次の字との詰め幅。
        kern: i32,
        /// 折り返しから見た種類。
        class: Class,
    },
}

/// 一つ分の、折り返しから見た形と行に足す形。印は折り返しでは無い。
#[flux_rs::spec(fn(Item) -> (Option<Glyph>, Laid))]
const fn sides(item: Item) -> (Option<Glyph>, Laid) {
    match item {
        Item::Break => (Some(Glyph::Break), Laid::Break),
        Item::Tab => (Some(Glyph::Tab), Laid::Tab),
        Item::Mark => (None, Laid::Mark),
        Item::Gap => (Some(Glyph::Letter(0, Class::Blank)), Laid::Gap),
        Item::Letter { letter, width, kern, class } => (Some(Glyph::Letter(width.saturating_add(kern), class)), Laid::Letter { letter, width, kern }),
    }
}

/// 並び `items` を幅 `width` で折り返した、上から順の行。`step` はタブの間隔。
///
/// # 契約
/// - 拒む: 二つ目の印、文字の前でない印、[`rows_within`] の拒むもの
/// - 後: 行ごとの文字と下線と幅。折り返した所の空白は消える @test(the_paragraph_keeps_the_letters) @test(sake::guests wrapdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Item], i32, TabStep) -> Result<Vec<Line>, Refusal>)]
pub fn paragraph(items: &[Item], width: i32, step: TabStep) -> Result<Vec<Line>, Refusal> {
    let (mut glyphs, mut laid, mut marks) = (Vec::with_capacity(items.len()), Vec::with_capacity(items.len()), 0usize);
    // 折り返しの番号ごとの、その一つ分 (と前の印) の `laid` の中の始まり。
    let mut starts = Vec::with_capacity(items.len());
    let mut from = 0usize;
    for &item in items {
        let (glyph, next) = sides(item);
        laid.push(next);
        if let Some(glyph) = glyph {
            glyphs.push(glyph);
            starts.push((from, laid.len()));
            from = laid.len();
        } else {
            marks = marks.saturating_add(1);
        }
    }
    if marks > 1 || from != laid.len() {
        return Err(Refusal::UnmeasuredMark);
    }
    let mut found = Vec::new();
    rows_within(&glyphs, width, step, |head, count, _| {
        // 並びの終わりと改行で終わる行は、終わりの空白とタブも寄せる幅に数える (guest/wrapalign.golden)。
        let end = head.saturating_add(count);
        let folded = end < glyphs.len() && !matches!(glyphs.get(end.saturating_sub(1)), Some(Glyph::Break));
        let mut lines = Lines::new(step);
        for &(begin, end) in starts.iter().skip(head).take(count) {
            for &next in laid.get(begin..end).into_iter().flatten() {
                lines.put(next)?;
            }
        }
        found.extend(lines.finish()?.into_iter().take(1).map(|line| if folded { line } else { Line { ink: line.width, ..line } }));
        Ok(())
    })?;
    Ok(found)
}

/// 長方形 `room` に高さ `height` ずつ並べる `count` 行の、数える行の数。`clipped` なら下より下から始まる行は数えない。
///
/// # 契約
/// - 後: `count` 以下で、切らなければ `count` @test(the_room_keeps_the_rows_that_start_in_it)
#[must_use]
#[flux_rs::spec(fn(usize, Area, Height) -> usize)]
pub const fn kept(count: usize, room: Area, Height { height, clipped }: Height) -> usize {
    let (mut top, mut taken) = (room.top, 0usize);
    while taken < count && !(clipped && top > room.bottom) {
        top = top.saturating_add(height);
        taken = taken.saturating_add(1);
    }
    taken
}

/// `room` の上から高さ `height` ずつ並べる行の、揃え方の位置から行の幅の背景の長方形。空の行は無い。
///
/// # 契約
/// - 後: 行ごとに、揃え方の位置から行の幅と高さ @test(the_backgrounds_follow_the_lines) @test(sake::guests wrapalign::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(&[Line], Area, Align, i64) -> Vec<Area>)]
pub fn backgrounds(lines: &[Line], room: Area, align: Align, height: i64) -> Vec<Area> {
    let (mut found, mut top) = (Vec::new(), room.top);
    for line in lines {
        let bottom = top.saturating_add(height);
        if line.width > 0 {
            let left = align.start(room, i64::from(line.width));
            found.push(Area { left, top, right: left.saturating_add(i64::from(line.width)), bottom });
        }
        top = bottom;
    }
    found
}

/// 行の高さと、長方形で切るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Height {
    /// 行の高さ。
    pub height: i64,
    /// DT_NOCLIP が無いか。
    pub clipped: bool,
}
