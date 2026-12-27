//! 一つの文字列を部分ごとに測った結果 (ScriptStringAnalyse) の、幅の切り詰めと、文字と位置の対応。
//!
//! 答えは Windows 実機 (guest/uspstr.golden) で測った。

use core::ops::Range;
use crate::position::{Line, Stops};

/// 一つの部分: 最初の文字の番号、文字の数、塊の中の止まる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 最初の文字の番号。
    pub at: usize,
    /// 文字の数。
    pub len: usize,
    /// 塊の中の止まる所。
    pub stops: Stops,
}

/// 幅に収まる文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// 収まる文字の数。
    pub chars: usize,
    /// 収まる文字の幅の和。
    pub inside: i32,
    /// 全ての文字の幅の和。
    pub size: i32,
}

/// 文字ごとの幅 `widths` のうち、幅 `limit` に前から収まる文字。`starts` は部分の最初の文字の番号。
///
/// # 契約
/// - 拒む: 幅の和が溢れれば `None`
/// - 後: 和が `limit` を越えない先頭の文字の並び。幅を使い切った後に始まる部分は、幅の無い文字も入れない @test(the_fit_is_the_longest_prefix) @test(sake::guests uspstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (溢れれば断る)
#[must_use]
#[flux_rs::spec(fn(&[i32], &[usize], i32) -> Option<Fit>)]
pub fn fitted(widths: &[i32], starts: &[usize], limit: i32) -> Option<Fit> {
    let (mut chars, mut inside, mut size) = (0usize, 0i32, 0i32);
    for (at, width) in widths.iter().enumerate() {
        size = size.checked_add(*width)?;
        let full = inside == limit && starts.contains(&at);
        if size <= limit && chars == at && inside <= size && !full {
            chars = chars.saturating_add(1);
            inside = size;
        }
    }
    Some(Fit { chars, inside, size })
}

/// 部分 `span` の文字と位置の対応。文字の幅は `widths` (文字列の全体) から引く。
///
/// # 契約
/// - 拒む: 文字の無い部分、幅の無い範囲、溢れる幅なら `None`
/// - 後: 一文字ずつの塊の、左から右の対応 @test(places_go_through_the_parts)
///
/// 篩型で絞らない: 番号はどの値でも (外なら断る)
#[flux_rs::spec(fn(&[i32], Span) -> Option<Line>)]
fn line_of(widths: &[i32], span: Span) -> Option<Line> {
    let order: Vec<u16> = (0..=u16::MAX).take(span.len).collect();
    let part = widths.get(span.at..span.at.checked_add(span.len)?)?;
    if order.len() != span.len {
        return None;
    }
    Line::new(&order, part, false, span.stops)
}

/// 文字 `at` の前の境目か、`trailing` なら後ろの境目の位置。
///
/// # 契約
/// - 拒む: 部分の外の番号か、部分の対応を作れなければ `None`
/// - 後: 前の部分の幅の和に、部分の中の位置を足した値 @test(places_go_through_the_parts) @test(sake::guests uspstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外なら断る)
#[must_use]
#[flux_rs::spec(fn(&[Span], &[i32], usize, bool) -> Option<i32>)]
pub fn place(spans: &[Span], widths: &[i32], at: usize, trailing: bool) -> Option<i32> {
    let mut start = 0i32;
    for &span in spans {
        let line = line_of(widths, span)?;
        let inside = at.checked_sub(span.at)?;
        if inside < span.len {
            return start.checked_add(line.place(i32::try_from(inside).ok()?, trailing)?);
        }
        start = start.checked_add(line.total())?;
    }
    None
}

/// 位置 `x` にある文字の番号と、文字の後ろの半分か。
///
/// # 契約
/// - 拒む: 部分の対応を作れないか、溢れる幅なら `None`
/// - 後: 負の位置は (-1, 1)。他は、文字の幅の中か終わりに `x` のある最初の部分 ([`Line::covers`]) の [`Line::char_at`]、無ければ (残した文字の数, 0) @test(places_go_through_the_parts) @test(sake::guests uspstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(&[Span], &[i32], i32) -> Option<(i32, i32)>)]
pub fn char_at(spans: &[Span], widths: &[i32], x: i32) -> Option<(i32, i32)> {
    if x < 0 {
        return Some((-1, 1));
    }
    let mut start = 0i32;
    for &span in spans {
        let line = line_of(widths, span)?;
        let end = start.checked_add(line.total())?;
        let inside = x.checked_sub(start)?;
        if line.covers(inside) {
            let (at, half) = line.char_at(inside)?;
            return Some((i32::try_from(span.at).ok()?.checked_add(at)?, half));
        }
        start = end;
    }
    Some((i32::try_from(widths.len()).ok()?, 0))
}

/// 文字の範囲 `selected` を選んだときの、背景の左端と右端 (右端は含まない、文字列の始まりから)。
///
/// # 契約
/// - 拒む: 残した文字の外の番号と、溢れる位置なら `None`
/// - 後: 選んだ文字が無ければ中の `None`。他は範囲の初めの文字の前の境目から、範囲の終わりの一つ前の文字の後ろの境目の 1 画素先まで (幅の和は越えない) @test(the_chosen_columns_reach_one_pixel_past) @test(the_chosen_columns_stay_inside) @test(sake::guests uspdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外なら断る)
#[must_use]
#[flux_rs::spec(fn(&[Span], &[i32], Range<i32>) -> Option<Option<(i64, i64)>>)]
pub fn chosen(spans: &[Span], widths: &[i32], selected: Range<i32>) -> Option<Option<(i64, i64)>> {
    let Range { start: first, end: last } = selected;
    if first >= last {
        return Some(None);
    }
    let edge = |at: i32, trailing: bool| usize::try_from(at).ok().and_then(|at| place(spans, widths, at, trailing));
    let (start, end) = edge(first, false).zip(edge(last.saturating_sub(1), true))?;
    let total: i64 = widths.iter().map(|width| i64::from(*width)).fold(0, i64::saturating_add);
    Some(Some((i64::from(start), i64::from(end).saturating_add(1).min(total))))
}

#[cfg(test)]
mod tests;
