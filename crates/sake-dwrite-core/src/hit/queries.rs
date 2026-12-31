//! 地図への問い合わせ: 点と位置と範囲。
//!
//! Windows 実機 (guest/dwhit.golden) で測った規則:
//! - 点は、下の端が点より下の初めの行 (無ければ最後の行) の、点より右に右の端を持つ初めの単位 (無ければ右の端の単位、左に外れれば左の端の単位)。
//! - 後ろ側は、単位の中ほどから右 (右から並ぶ単位は左)。改行には後ろ側が無い。
//! - 中かは、答える当たりの箱の中か (縁を含む)。
//! - 文字列より後ろの位置は、最後の単位の後ろ側に、長さと幅の 0 の当たりを置く。
//! - 範囲は、行と階層の変わり目と、行の中のオブジェクトと、切り詰めた所で分ける。始めと終わりは単位の初めへ切り下げる。

use core::ops::Range;

use sake_num::{Absent, OrAbsent as _};

use super::{Kind, Map, Row, Unit};
use crate::place::Rise;

/// 当たりの寸法 (DWRITE_HIT_TEST_METRICS)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// 初めの単位の位置。
    pub position: u32,
    /// 単位の数。
    pub length: u32,
    /// 左の端。
    pub left: f32,
    /// 上の端。
    pub top: f32,
    /// 幅。
    pub width: f32,
    /// 高さ。
    pub height: f32,
    /// 双方向の階層。
    pub level: u32,
    /// 文字か。
    pub text: bool,
    /// 切り詰めたか。
    pub trimmed: bool,
}

impl Found {
    /// DWRITE_HIT_TEST_METRICS の 9 語。
    ///
    /// # 契約
    /// - 後: 位置・長さ・左・上・幅・高さ・階層・文字か・切り詰めたか @test(a_position_is_answered_by_its_unit)
    #[must_use]
    pub fn words(self) -> [u32; 9] {
        [self.position, self.length, self.left.to_bits(), self.top.to_bits(), self.width.to_bits(), self.height.to_bits(), self.level, u32::from(self.text), u32::from(self.trimmed)]
    }
}

/// 点の当たり。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// 後ろ側か。
    pub trailing: bool,
    /// レイアウトの中か。
    pub inside: bool,
    /// 当たり。
    pub found: Found,
}

/// 行 `row` の、上下 `rise` の単位の上の端と高さ。
fn boxed(row: &Row, rise: Rise) -> (f32, f32) {
    if row.hidden { (row.top, 0.0) } else { (row.top + row.baseline - rise.ascent, rise.ascent + rise.descent) }
}

/// 高さに入らない行は、点と位置には、その全てを合わせた一つの単位で答える。
fn joined(map: &Map, row: &Row, found: Found) -> Found {
    let first = map.rows.iter().find(|row| row.hidden).and_then(|row| row.units.first());
    match first.filter(|_| row.hidden) {
        Some(first) => Found { position: first.position, length: map.total.saturating_sub(first.position), ..found },
        None => found,
    }
}

/// 行 `row` の単位 `unit` の当たり。
fn found(row: &Row, unit: &Unit) -> Found {
    let (top, height) = boxed(row, unit.rise);
    let trimmed = matches!(unit.kind, Kind::Trimmed(_));
    Found { position: unit.position, length: unit.length, left: unit.left, top, width: unit.width, height, level: unit.level, text: unit.kind != Kind::Object, trimmed }
}

/// 単位の前側と後ろ側の横の位置。
fn edges(unit: &Unit) -> [f32; 2] {
    let right = unit.left + unit.width;
    if unit.level.is_multiple_of(2) { [unit.left, right] } else { [right, unit.left] }
}

/// 文字列より後ろの当たり: 最後の行の最後の単位の後ろ側。単位の無い行は、行の左の端。
fn past(map: &Map) -> Found {
    let Some(row) = map.rows.last() else {
        return Found { position: map.total, length: 0, left: 0.0, top: 0.0, width: 0.0, height: 0.0, level: map.level, text: true, trimmed: false };
    };
    if let Some(unit) = row.units.last() {
        let [_, after] = edges(unit);
        Found { position: map.total, length: 0, left: after, width: 0.0, ..found(row, unit) }
    } else {
        let (top, height) = boxed(row, map.empty);
        Found { position: map.total, length: 0, left: row.left, top, width: 0.0, height, level: map.level, text: true, trimmed: row.hidden }
    }
}

/// 位置 `at` の単位とその行。
fn holding(map: &Map, at: u32) -> Option<(&Row, &Unit)> {
    for row in &map.rows {
        if let Some(unit) = row.units.iter().find(|unit| (unit.position..unit.position.saturating_add(unit.length)).contains(&at)) {
            return Some((row, unit));
        }
    }
    None
}

/// HitTestTextPosition: 位置 `at` の前側か後ろ側 (`trailing`) の点と、当たり。
///
/// # 契約
/// - 後: 位置を含む単位の端の点。文字列より後ろは最後の単位の後ろ側 @test(a_position_is_answered_by_its_unit)
#[must_use]
pub fn position(map: &Map, at: u32, trailing: bool) -> ([f32; 2], Found) {
    let Some((row, unit)) = holding(map, at) else {
        let found = past(map);
        return ([found.left, found.top], found);
    };
    let [before, after] = edges(unit);
    let found = joined(map, row, found(row, unit));
    ([if trailing { after } else { before }, found.top], found)
}

/// 点 `(x, y)` が当たり `found` の箱の中か (縁を含む)。
fn within(found: &Found, [x, y]: [f32; 2]) -> bool {
    x >= found.left && x <= found.left + found.width && y >= found.top && y <= found.top + found.height
}

/// HitTestPoint: 点 `(x, y)` の当たり。
///
/// # 契約
/// - 後: 点のある行の単位と、後ろ側か・中か @test(a_point_is_answered_by_a_unit_of_its_row)
#[must_use]
pub fn point(map: &Map, [x, y]: [f32; 2]) -> Point {
    let row = map.rows.iter().find(|row| y < row.top + row.height).or_else(|| map.rows.last());
    let mut seen: Vec<&Unit> = row.into_iter().flat_map(|row| &row.units).collect();
    // 印の無い切り詰めの幅 0 の単位は、ほかに単位があれば点に当たらない。
    if seen.len() > 1 {
        seen.retain(|unit| unit.kind != Kind::Trimmed(None) || unit.width > 0.0);
    }
    seen.sort_by(|one, other| one.left.total_cmp(&other.left).then_with(|| one.width.total_cmp(&other.width)));
    let chosen = if seen.first().is_some_and(|first| x < first.left) { seen.first() } else { seen.iter().find(|unit| x < unit.left + unit.width).or_else(|| seen.last()) };
    let Some((row, unit)) = row.zip(chosen) else {
        let found = past(map);
        return Point { trailing: false, inside: within(&found, [x, y]), found };
    };
    let half = x >= unit.left + unit.width / 2.0;
    let trailing = unit.kind != Kind::Break && half != (unit.level % 2 == 1);
    let mut found = joined(map, row, found(row, unit));
    if let Kind::Trimmed(Some(sign)) = unit.kind {
        let (top, height) = boxed(row, sign);
        (found.top, found.height, found.text) = (top, height, false);
    }
    Point { trailing, inside: within(&found, [x, y]), found }
}

/// 位置 `at` を含む単位の初め。文字列より後ろは文字列の終わり。
fn floored(map: &Map, at: u32) -> u32 {
    holding(map, at).map(|(_, unit)| unit.position).absent(Absent::PastEnd, map.total)
}

/// 行 `row` の全体の高さの、左の端 `left`・幅 0 の当たり。`unit` の階層と中身を持つ。
fn tall(row: &Row, unit: &Unit, left: f32) -> Found {
    Found { length: 0, left, top: row.top, width: 0.0, height: row.height, ..found(row, unit) }
}

/// 範囲の一つの行の当たりを足す。
fn row_ranged(row: &Row, [start, end]: [u32; 2], [floor_start, floor_end]: [u32; 2], listed: &mut Vec<Found>) {
    let mut open: Option<(Found, f32)> = None;
    for unit in &row.units {
        if !(unit.position < end && unit.position.saturating_add(unit.length) > start) {
            continue;
        }
        let whole = unit.position.saturating_add(unit.length) <= floor_end;
        // 範囲に全ては入らない行の中のオブジェクトは答えない。
        if !whole && unit.kind == Kind::Object && unit.position >= floor_end && floor_end > floor_start {
            continue;
        }
        let alone = matches!(unit.kind, Kind::Object | Kind::Trimmed(_));
        let joins = !alone && open.is_some_and(|(found, _)| found.level == unit.level);
        if !joins {
            listed.extend(open.take().map(|(found, _)| found));
        }
        let (length, width) = if whole { (unit.length, unit.width) } else { (0, 0.0) };
        match unit.kind {
            Kind::Trimmed(sign) => {
                let [before, after] = edges(unit);
                let mut after_sign = before;
                if sign.is_some() {
                    listed.push(Found { width: unit.width, text: false, trimmed: false, ..tall(row, unit, unit.left) });
                    after_sign = after;
                }
                listed.push(Found { length, ..tall(row, unit, after_sign) });
            }
            Kind::Object => {
                // 行の初めのオブジェクトから始まる範囲は、前に空の文字の当たりを置く。
                if unit.position == 0 && start == 0 {
                    listed.push(Found { text: true, ..tall(row, unit, unit.left) });
                }
                listed.push(Found { length, width, ..tall(row, unit, unit.left) });
            }
            Kind::Text | Kind::Break => match &mut open {
                Some((found, _)) => {
                    found.length = found.length.saturating_add(length);
                    found.width += width;
                    found.left = found.left.min(unit.left);
                }
                None => open = Some((Found { length, width, ..tall(row, unit, unit.left) }, unit.left)),
            },
        }
    }
    listed.extend(open.map(|(found, _)| found));
}

/// HitTestTextRange: 位置の範囲 `asked` の当たりの並び (レイアウトの左上が原点)。
///
/// # 契約
/// - 後: 行と階層と特別な単位で分けた当たり。空の範囲は幅 0 の一つ @test(a_range_is_split_and_floored)
#[must_use]
pub fn ranged(map: &Map, asked: Range<u32>) -> Vec<Found> {
    let start = asked.start.min(map.total);
    let end = asked.end.min(map.total).max(start);
    let (floor_start, floor_end) = (floored(map, start), floored(map, end));
    let mut listed = Vec::new();
    if start == end {
        if let Some((row, unit)) = holding(map, floor_start) {
            let [before, _] = edges(unit);
            listed.push(Found { text: unit.kind != Kind::Object, ..tall(row, unit, before) });
        } else {
            let at = past(map);
            let row = map.rows.last();
            let (top, height) = row.map(|row| (row.top, row.height)).absent(Absent::NotFound, (at.top, at.height));
            listed.push(Found { top, height, ..at });
        }
        return listed;
    }
    for row in &map.rows {
        row_ranged(row, [start, end], [floor_start, floor_end.max(floor_start)], &mut listed);
    }
    listed
}
