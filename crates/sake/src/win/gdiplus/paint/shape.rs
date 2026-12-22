//! 辺で囲んだ形の塗り。角は 1/16 画素の位置で、回る向きの和が 0 でない所を塗る。

#[cfg(kani)]
mod proofs;

use std::ops::Range;

use sake_cpu::alu::low32;

use crate::win::division::ceil_div;
use crate::win::gdiplus::paint::area::{Samples, density, sample_place};
use crate::win::gdiplus::paint::cover::Strip;

/// 装置の 1/16 画素の位置。
pub(super) type Spot = (i32, i32);

/// 上から下へ向けた辺。位置は 1/16 標本。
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
    ///
    /// # 契約
    /// - 後: 上の端が下の端より下に無い
    ///
    /// 篩型で絞らない: 位置はゲストの値でどの値でも
    #[flux_rs::spec(fn(Spot, Spot) -> Edge)]
    const fn between(from: Spot, to: Spot) -> Edge {
        if to.1 < from.1 { Edge { top: to, bottom: from, turn: -1 } } else { Edge { top: from, bottom: to, turn: 1 } }
    }

    /// 標本の行 `row` での、辺の右の始めの標本。
    ///
    /// # 契約
    /// - 拒む: 上の端以上で下の端より上の行でなければ `None`
    /// - 後: 行と辺の交わる位置以上の、最小の標本 @kani(gdiplus_edge_crossings)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> Option<i32>)]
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
        Some(low32(sample.cast_unsigned()).cast_signed())
    }
}

/// 辺で囲んだ形。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// 辺。
    edges: Vec<Edge>,
    /// 画素の横と縦の標本の数。
    per: (i32, i32),
}

impl Shape {
    /// 角 `corners` を順に結んで閉じた形を、縁の滑らかさ `smoothing` で塗る形。
    ///
    /// # 契約
    /// - 後: 角が無ければ辺も無い @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はゲストの値でどの値でも
    #[flux_rs::spec(fn(&[Spot], u32) -> Shape)]
    pub(super) fn of(corners: &[Spot], smoothing: u32) -> Shape {
        let per = density(smoothing);
        let placed: Vec<Spot> = corners.iter().map(|(x, y)| (sample_place(*x, per.0), sample_place(*y, per.1))).collect();
        let next = placed.iter().skip(1).chain(placed.first());
        Shape { edges: placed.iter().zip(next).map(|(from, to)| Edge::between(*from, *to)).collect(), per }
    }

    /// 線分 `from`-`to` の上を、半径半画素の菱形が動いた跡。
    ///
    /// # 契約
    /// - 後: 横に長い線 (同じ長さも) は上下に、縦に長い線は左右に半画素ずつ太り、両端は菱形の角で尖る @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はゲストの値でどの値でも
    #[flux_rs::spec(fn(Spot, Spot, u32) -> Shape)]
    pub(super) fn swept(from: Spot, to: Spot, smoothing: u32) -> Shape {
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
        Shape::of(&[moved(from, back), moved(from, ahead), moved(from, side), moved(to, side), moved(to, other), moved(to, back)], smoothing)
    }

    /// 一画素の標本の数。
    ///
    /// # 契約
    /// - 後: 横と縦の数の積
    ///
    /// 篩型で絞らない: 数は 1、32、64 だけ
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn full(&self) -> u32 {
        self.per.0.unsigned_abs().wrapping_mul(self.per.1.unsigned_abs())
    }

    /// 高さ `height` の絵の、辺のある行。
    ///
    /// # 契約
    /// - 後: 標本の行に辺のある画素の行を全て含む @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 高さはどの値でも
    #[flux_rs::spec(fn(&Self, u32) -> Range<u32>)]
    pub(super) fn lines(&self, height: u32) -> Range<u32> {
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
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> Vec<Samples>)]
    fn inside(&self, row: i32) -> Vec<Samples> {
        let mut crossings: Vec<(i32, i32)> = self.edges.iter().filter_map(|edge| edge.crossing(row).map(|at| (at, edge.turn))).collect();
        crossings.sort_unstable();
        let mut inside = Vec::new();
        let (mut around, mut start) = (0i32, 0);
        for (at, turn) in crossings {
            if around == 0 {
                start = at;
            }
            around = around.wrapping_add(turn);
            if around == 0 {
                inside.push(Samples { start, end: at, per: self.per.0 });
            }
        }
        inside
    }

    /// 幅 `width` の絵の行 `y` の塗り。
    ///
    /// # 契約
    /// - 後: 画素の中の標本の行ごとの、形の中の標本の数の和 @test(sake::guests gdipdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, u32, u32) -> Strip)]
    pub(super) fn strip(&self, y: u32, width: u32) -> Strip {
        let first = y.cast_signed().wrapping_mul(self.per.1);
        let mut spans = Vec::new();
        for row in 0..self.per.1 {
            spans.extend(self.inside(first.wrapping_add(row)));
        }
        spans.retain(|span| !span.pixels(width).is_empty());
        let start = spans.iter().map(|span| span.pixels(width).start).min();
        let end = spans.iter().map(|span| span.pixels(width).end).max();
        let columns = start.zip(end).map_or(0..0, |(start, end)| start..end);
        let count = |x: u32| spans.iter().fold(0u32, |sum, span| sum.wrapping_add(span.count(x)));
        Strip { first: columns.start, counts: columns.map(count).collect() }
    }
}
