//! 文字のレイアウトの当たり判定の地図: 行ごとの、当たりの単位の並び (IDWriteTextLayout::HitTestPoint・HitTestTextPosition・
//! HitTestTextRange・DetermineMinWidth)。
//!
//! 決まりは Windows 実機 (guest/dwhit.golden) で測った:
//! - 当たりの単位は文字のまとまりで、行の中のオブジェクトは一つの単位。切り詰めて描かないまとまりは、合わせて一つの単位になり、
//!   幅は切り詰めの印の幅 (印が無ければ 0)。高さに入らない行は、行の全体が幅も高さも 0 の一つの単位になる。
//! - 単位の上の端は、行の基線からその書体の上がりを引いた位置で、高さは書体の上がりと下がりの和。
//! - 右から読むレイアウトでは、右から並ぶ単位の階層は 1、左から並ぶ単位は 2。左から読むなら 0。

mod narrowest;
mod queries;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

use crate::compose::{Composed, Placed};
use crate::ink::{Width, spots};
use crate::levels::level_of;
use crate::place::{Rise, parts};
use crate::typeset::Piece;
use crate::wrap::Role;

pub use narrowest::narrowest;
pub use queries::{Found, Point, point, position, ranged};

/// 単位の中身。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// 文字。
    Text,
    /// 改行 (後ろ側は無い)。
    Break,
    /// 行の中のオブジェクト。
    Object,
    /// 切り詰めた文字。印があれば、印の上下。
    Trimmed(Option<Rise>),
}

/// 当たりの一つの単位。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    /// 初めの単位の位置。
    pub position: u32,
    /// 単位の数。
    pub length: u32,
    /// レイアウトの左の端からの左の端。
    pub left: f32,
    /// 幅。
    pub width: f32,
    /// 基線からの上下。
    pub rise: Rise,
    /// 双方向の階層。
    pub level: u32,
    /// 中身。
    pub kind: Kind,
}

/// 一つの行。
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// レイアウトの上の端からの上の端。
    pub top: f32,
    /// 高さ。
    pub height: f32,
    /// 行の上から基線まで。
    pub baseline: f32,
    /// 行の左の端。
    pub left: f32,
    /// 単位の並び (文字の順)。
    pub units: Vec<Unit>,
    /// 高さに入らない行か。
    pub hidden: bool,
}

/// 地図: 行の並びと、文字列の単位の数と、段落の階層。
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    /// 行。
    pub rows: Vec<Row>,
    /// 文字列の単位の数。
    pub total: u32,
    /// 段落の階層 (右から読むなら 1)。
    pub level: u32,
    /// 文字の無い所の書体の上下。
    pub empty: Rise,
}

/// 行の中で並ぶ一つ: 単位になるまとまりと、右から並ぶか。
#[derive(Clone, Copy, Debug)]
struct Entry {
    unit: Unit,
    turned: bool,
}

/// まとまり `piece` の単位の中身。
const fn kind_of(piece: &Piece) -> Kind {
    if piece.object != 0 {
        Kind::Object
    } else if matches!(piece.cluster.role, Role::Newline | Role::Return) {
        Kind::Break
    } else {
        Kind::Text
    }
}

/// 切り詰めて描かない文字の単位か。
const fn is_trimmed(entry: &Entry) -> bool {
    matches!(entry.unit.kind, Kind::Trimmed(_))
}

/// 行 `placed` の、並びの順の単位。`own` は行のまとまり、`turned` はそれぞれの向き、`first` は行の初めの位置、`sign` は印の上下。
fn entries(own: &[Piece], placed: &Placed, turned: &[bool], first: u32, sign: Option<Rise>) -> Vec<Entry> {
    let backward = !turned.is_empty();
    let mut listed: Vec<Entry> = Vec::with_capacity(own.len().saturating_add(1));
    let mut at = first;
    let sign = placed.sign.as_ref().zip(sign);
    for (index, piece) in own.iter().enumerate() {
        let length = u32::from(piece.cluster.length);
        let flipped = turned.get(index).copied().absent_default(Absent::PastEnd);
        // 切り詰めた所の後ろの改行は、描かない文字に含めない。
        let cut_away = index >= placed.kept.head && index < placed.kept.tail && !matches!(piece.cluster.role, Role::Newline | Role::Return);
        let hidden = !placed.row.shown || cut_away;
        // 描かないまとまりは続いて並ぶので、直前の単位にまとめられる。
        let joined = hidden && listed.last().is_some_and(is_trimmed);
        if joined {
            let last = listed.len().saturating_sub(1);
            if let Some(entry) = listed.get_mut(last) {
                entry.unit.length = entry.unit.length.saturating_add(length);
            }
        } else {
            let (width, rise, kind) = if !hidden {
                (piece.cluster.width, piece.rise, kind_of(piece))
            } else if placed.row.shown {
                (sign.map(|(piece, _)| piece.cluster.width).absent(Absent::Omitted, 0.0), piece.rise, Kind::Trimmed(sign.map(|(_, rise)| rise)))
            } else {
                (0.0, Rise::default(), Kind::Trimmed(None))
            };
            listed.push(Entry { unit: Unit { position: at, length, left: 0.0, width, rise, level: level_of(backward.then_some(flipped)), kind }, turned: flipped });
        }
        at = at.saturating_add(length);
    }
    // 次の行が高さに入らないので、行の終わりに印だけを置く形。
    if let (false, Some((piece, rise)), true) = (listed.iter().any(is_trimmed), sign, placed.row.shown) {
        let unit = Unit { position: at, length: 0, left: 0.0, width: piece.cluster.width, rise: piece.rise, level: level_of(backward.then_some(false)), kind: Kind::Trimmed(Some(rise)) };
        listed.push(Entry { unit, turned: false });
    }
    listed
}

/// 置いたレイアウト `composed` の地図。`sign` は切り詰めの印の上下、`paragraph` は段落の階層。
///
/// # 契約
/// - 後: 行ごとに、描く位置に単位を置く。切り詰めたまとまりは一つの単位 @test(units_follow_one_another) @test(sake::guests dwhit::the_default_host_matches_windows)
#[must_use]
pub fn mapped(composed: &Composed, sign: Option<Rise>, paragraph: u32) -> Map {
    let ranges = parts(composed.lines.iter().map(|placed| placed.line.clusters));
    let mut rows = Vec::with_capacity(composed.lines.len());
    let (mut top, mut first) = (composed.top, 0_u32);
    for (placed, range) in composed.lines.iter().zip(ranges) {
        let own = composed.pieces.get(range.clone()).absent_default(Absent::PastEnd);
        let turned = composed.turned.get(range).absent_default(Absent::PastEnd);
        let listed = entries(own, placed, turned, first, sign);
        let widths: Vec<Width> = listed.iter().map(|one| Width { width: one.unit.width, turned: one.turned }).collect();
        let backward = !composed.turned.is_empty();
        let lefts = spots(&widths, placed.across.left, backward);
        let units = listed.iter().zip(lefts).map(|(one, spot)| Unit { left: if backward && one.turned { spot - one.unit.width } else { spot }, ..one.unit }).collect();
        rows.push(Row { top, height: placed.row.height, baseline: placed.row.baseline, left: placed.across.left + 0.0, units, hidden: !placed.row.shown });
        top += placed.row.height;
        first = first.saturating_add(placed.line.length);
    }
    Map { rows, total: first, level: paragraph, empty: composed.empty }
}
