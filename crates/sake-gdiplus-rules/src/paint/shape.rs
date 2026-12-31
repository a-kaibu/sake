//! 辺で囲んだ形の塗り。角は 1/16 画素の位置で、回る向きの和が 0 でない所を塗る。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use sake_num::low_word;

use sake_raster::division::ceil_div;
use crate::paint::area::{Samples, density, sample_place};
use crate::paint::cover::{Line, Strip};

/// 装置の 1/16 画素の位置。
pub type Spot = (i32, i32);

/// 上から下へ向けた辺。位置は 1/16 標本。
/// 端の菱形の下の四分の一。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quadrant {
    /// 左下。
    LowerLeft,
    /// 右下。
    LowerRight,
}

/// 長さの無い線に接する両端で、端の点まで欠ける四分の一。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    /// 始めの端。
    pub head: Option<Quadrant>,
    /// 終わりの端。
    pub tail: Option<Quadrant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    /// 上の端。
    top: Spot,
    /// 下の端。
    bottom: Spot,
    /// 形を回る向き。下へ進めば 1、上へ進めば -1。
    turn: i32,
}

impl Edge {
    /// `from` から `to` への辺。
    const fn between(from: Spot, to: Spot) -> Edge {
        if to.1 < from.1 { Edge { top: to, bottom: from, turn: -1 } } else { Edge { top: from, bottom: to, turn: 1 } }
    }

    /// 標本の行 `row` での、辺の右の始めの標本。
    ///
    /// # 契約
    /// - 拒む: 上の端以上で下の端より上の行でなければ `None`
    /// - 後: 行と辺の交わる位置以上の、最小の標本 @kani(gdiplus_edge_crossings)
    fn crossing(&self, row: i32) -> Option<i32> {
        let place = i64::from(row).wrapping_mul(16);
        let (top, bottom) = (i64::from(self.top.1), i64::from(self.bottom.1));
        if place < top || bottom <= place {
            return None;
        }
        let tall = bottom.wrapping_sub(top);
        let slant = i64::from(self.bottom.0).wrapping_sub(i64::from(self.top.0));
        let reached = i64::from(self.top.0).wrapping_mul(tall).wrapping_add(place.wrapping_sub(top).wrapping_mul(slant));
        let sample = ceil_div(reached, tall.wrapping_mul(16));
        Some(low_word(sample.cast_unsigned()).cast_signed())
    }
}

/// 辺で囲んだ形。
#[derive(Debug, PartialEq, Eq)]
pub struct Shape {
    /// 辺。
    edges: Vec<Edge>,
    /// 画素の横と縦の標本の数。
    per: (i32, i32),
    /// 回る向きの和でなく、交わりの数の偶奇で内を決めるか。
    alternate: bool,
}

impl Shape {
    /// 角 `corners` を順に結んで閉じた形を、縁の滑らかさ `smoothing` で塗る形。
    ///
    /// # 契約
    /// - 後: 角が無ければ辺も無い @test(sake::guests gdipdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn of(corners: &[Spot], smoothing: u32) -> Shape {
        let per = density(smoothing);
        let placed: Vec<Spot> = corners.iter().map(|(x, y)| (sample_place(*x, per.0), sample_place(*y, per.1))).collect();
        let next = placed.iter().skip(1).chain(placed.first());
        Shape { edges: placed.iter().zip(next).map(|(from, to)| Edge::between(*from, *to)).collect(), per, alternate: false }
    }

    /// 角の並び `contours` をそれぞれ順に結んで閉じた形を合わせた形。
    ///
    /// # 契約
    /// - 後: 各並びの [`Shape::of`] の辺を集めた形 @proptest(sake_gdiplus_rules::paint::tests::one_contour_is_the_shape_of_its_corners)
    #[must_use]
    pub fn contours(contours: &[Vec<Spot>], smoothing: u32) -> Shape {
        let edges = contours.iter().flat_map(|contour| Shape::of(contour, smoothing).edges).collect();
        Shape { edges, ..Shape::of(&[], smoothing) }
    }

    /// この形に `other` の辺を足した形。回る向きの同じ形なら、二つを合わせた所を塗る。
    ///
    /// # 契約
    /// - 後: 両方の辺を持つ形 @proptest(sake_gdiplus_rules::paint::tests::one_contour_is_the_shape_of_its_corners)
    pub(crate) fn add(&mut self, other: Shape) {
        self.edges.extend(other.edges);
    }

    /// 同じ辺で、交わりの数が奇数の所を内とする形 (`FillModeAlternate`)。
    ///
    /// # 契約
    /// - 後: 上の形 @test(sake::guests gdippoly::the_default_host_matches_windows)
    #[must_use]
    pub fn alternating(self) -> Shape {
        Shape { alternate: true, ..self }
    }

    /// 線分 `from`-`to` の上を、半径半画素の菱形が動いた跡。
    ///
    /// # 契約
    /// - 後: 横に長い線 (同じ長さも) は上下に、縦に長い線は左右に半画素ずつ太り、両端は菱形の角で尖る @test(sake::guests gdipdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn swept(from: Spot, to: Spot, smoothing: u32) -> Shape {
        Shape::swept_to(from, to, smoothing, Cut::default())
    }

    /// [`Shape::swept`] の、長さの無い線に接する端を `cut` で決めた形。
    ///
    /// # 契約
    /// - 後: 端の下の四分の一の辺が [`Cut`] の指すものなら、その辺が端の点を通る @proptest(sake_gdiplus_rules::stroke::tests::a_cut_end_covers_no_more)
    #[must_use]
    pub fn swept_to(from: Spot, to: Spot, smoothing: u32, cut: Cut) -> Shape {
        const HALF: i32 = 8;
        let (across, down) = (to.0.wrapping_sub(from.0), to.1.wrapping_sub(from.1));
        let side = if across.unsigned_abs() < down.unsigned_abs() {
            (if down < 0 { HALF.wrapping_neg() } else { HALF }, 0)
        } else {
            (0, if across < 0 { HALF } else { HALF.wrapping_neg() })
        };
        let turned = |(x, y): Spot| (y, x.wrapping_neg());
        let moved = |spot: Spot, by: Spot| (spot.0.wrapping_add(by.0), spot.1.wrapping_add(by.1));
        let ahead = turned(side);
        let (back, other) = (turned(ahead), turned(turned(ahead)));
        // 長さの無い線に接する端は、下の四分の一の辺が端の点を通るように欠ける (実機のとおり、guest/gdippie.golden)
        let lies = |quadrant: Option<Quadrant>, a: Spot, b: Spot| {
            let edge = match quadrant {
                Some(Quadrant::LowerLeft) => [(0, HALF), (HALF.wrapping_neg(), 0)],
                Some(Quadrant::LowerRight) => [(HALF, 0), (0, HALF)],
                None => return false,
            };
            [a, b] == edge
        };
        let mut corners = vec![moved(from, back)];
        for (a, b) in [(back, ahead), (ahead, side)] {
            if lies(cut.head, a, b) {
                corners.push(from);
            }
            corners.push(moved(from, b));
        }
        corners.push(moved(to, side));
        for (a, b) in [(side, other), (other, back)] {
            if lies(cut.tail, a, b) {
                corners.push(to);
            }
            corners.push(moved(to, b));
        }
        Shape::of(&corners, smoothing)
    }

    /// 一画素の標本の数。
    #[must_use]
    pub const fn full(&self) -> u32 {
        self.per.0.unsigned_abs().wrapping_mul(self.per.1.unsigned_abs())
    }

    /// 高さ `height` の絵の、辺のある行。
    ///
    /// # 契約
    /// - 後: 標本の行に辺のある画素の行を全て含む @test(sake::guests gdipdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn lines(&self, height: u32) -> Range<u32> {
        let top = self.edges.iter().map(|edge| ceil_div(edge.top.1, 16)).min();
        let bottom = self.edges.iter().map(|edge| ceil_div(edge.bottom.1, 16)).max();
        match (top, bottom) {
            (Some(start), Some(end)) => Samples { start, end, per: self.per.1 }.pixels(height),
            (None, _) | (_, None) => 0..0,
        }
    }

    /// 標本の行 `row` の、形の中の標本の範囲。
    ///
    /// # 契約
    /// - 後: 左から、回る向きの和が 0 から離れて 0 へ戻るまでの範囲 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    fn inside(&self, row: i32) -> Vec<Samples> {
        let mut crossings: Vec<(i32, i32)> = self.edges.iter().filter_map(|edge| edge.crossing(row).map(|at| (at, edge.turn))).collect();
        crossings.sort_unstable();
        let mut inside = Vec::new();
        let (mut around, mut start) = (0i32, 0);
        for (at, turn) in crossings {
            if around == 0 {
                start = at;
            }
            around = if self.alternate { around ^ 1 } else { around.wrapping_add(turn) };
            if around == 0 {
                inside.push(Samples { start, end: at, per: self.per.0 });
            }
        }
        inside
    }

    /// 行の塗り。
    ///
    /// # 契約
    /// - 後: 画素の中の標本の行ごとの、形の中の標本の数の和 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn strip(&self, Line { y, width }: Line) -> Strip {
        let first = y.cast_signed().wrapping_mul(self.per.1);
        let mut spans = Vec::new();
        for row in 0..self.per.1 {
            spans.extend(self.inside(first.wrapping_add(row)));
        }
        spans.retain(|span| !span.pixels(width).is_empty());
        let start = spans.iter().map(|span| span.pixels(width).start).min();
        let end = spans.iter().map(|span| span.pixels(width).end).max();
        let columns = start.zip(end).map(|(start, end)| start..end).absent(Absent::Empty, 0..0);
        let count = |x: u32| spans.iter().fold(0u32, |sum, span| sum.wrapping_add(span.count(x)));
        Strip { first: columns.start, counts: columns.map(count).collect() }
    }
}
