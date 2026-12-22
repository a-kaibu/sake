//! 1/16 画素の格子の多角形が、画素を覆う割合。
//!
//! 滑らかに塗るときは一画素を 8 x 8 に分けた点、そうでなければ画素の真ん中の点ごとに、縁の間にあるかを決める。縁は上の端の行から
//! 下の端の行の前までに掛かり、行の上の横の位置は切り上げる (guest/d2dgeom.golden の line.* の行)。

use super::flat::Mark;
use super::image::Area;
use crate::win::division::ceil_div;

#[cfg(kani)]
mod proofs;

/// 頂点の格子の、一画素の段の数。
const GRID: i64 = 16;

/// 一つの縁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    /// 掛かる最初の行。
    first: i64,
    /// 掛からなくなる行。
    end: i64,
    /// 上の端 (横、縦)。
    top: [i64; 2],
    /// 上の端から下の端まで (横、縦)。
    run: [i64; 2],
    /// 下向きの縁なら 1、上向きなら -1。
    turn: i32,
}

impl Edge {
    /// 点 `from` から `to` への縁。一方の向きの一画素の点の数は `samples`。
    ///
    /// # 契約
    /// - 拒む: どの点の行も通らなければ `None`
    /// - 後: 点の間隔を [`GRID`] とした座標の縁 @kani(d2d_edges_cover_rows)
    ///
    /// 篩型で絞らない: 点はどの値でも (64 ビットで計算する)
    #[flux_rs::spec(fn([i32; 2], [i32; 2], i64) -> Option<Edge>)]
    fn new(from: Mark, to: Mark, samples: i64) -> Option<Edge> {
        let scaled = |point: Mark| point.map(|at| i64::from(at).saturating_mul(samples));
        let ([x, y], [across, down]) = (scaled(from), scaled(to));
        let ([left, top], [right, bottom], turn) = if down < y { ([across, down], [x, y], -1) } else { ([x, y], [across, down], 1) };
        let (first, end) = (ceil_div(top, GRID), ceil_div(bottom, GRID));
        (first < end).then(|| Edge { first, end, top: [left, top], run: [right.saturating_sub(left), bottom.saturating_sub(top)], turn })
    }

    /// 行 `row` で、縁の右にある最初の点。
    ///
    /// # 契約
    /// - 前: `row` は縁の掛かる行 @caller
    /// - 後: 行の上の横の位置を切り上げた点の番号 @kani(d2d_edges_cover_rows) @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 行はどの値でも (64 ビットで計算する)
    #[flux_rs::spec(fn(&Self, i64) -> i64)]
    fn crossing(&self, row: i64) -> i64 {
        let ([x, y], [across, down]) = (self.top, self.run);
        let below = row.saturating_mul(GRID).saturating_sub(y);
        ceil_div(x.saturating_mul(down).saturating_add(below.saturating_mul(across)), down.saturating_mul(GRID))
    }
}

/// 画素ごとの、覆う割合の表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mask {
    /// 表の範囲。
    area: Area,
    /// 上の行から順の、画素ごとの割合 (255 で全て)。
    levels: Vec<u8>,
}

/// 一画素の 64 の点のうち `count` を覆う割合。
///
/// # 契約
/// - 後: 256 段のバイトにした割合。64 なら 255、0 なら 0 @kani(d2d_sample_levels)
///
/// 篩型で絞らない: 数はどの値でも (64 より多ければ全て)
#[flux_rs::spec(fn(u32) -> u8)]
pub(super) fn level(count: u32) -> u8 {
    let [_, level, ..] = count.min(64).saturating_mul(1020).saturating_add(128).to_le_bytes();
    level
}

/// 一行の点の、画素ごとの覆った数の足し方。
#[derive(Clone, Copy, Debug)]
struct Row {
    /// 行の最初の点。
    first: i64,
    /// 行の点の数。
    length: i64,
    /// 一方の向きの一画素の点の数。
    samples: i64,
    /// 一つの点の重さ。
    weight: u32,
}

impl Row {
    /// 点 `from` から `to` の前までを、画素の数え `counts` に足す。
    ///
    /// # 契約
    /// - 後: 行の中の点の重さを、その画素に足す。行の外の点は足さない @kani(d2d_rows_count_samples)
    /// - 変える: counts
    ///
    /// 篩型で絞らない: 点はどの値でも (行の中に寄せる)
    #[flux_rs::spec(fn(&Self, (i64, i64), &mut [u32]))]
    fn add(&self, (from, to): (i64, i64), counts: &mut [u32]) {
        let place = |at: i64| usize::try_from(at.saturating_sub(self.first).clamp(0, self.length)).unwrap_or_default();
        let (from, to, samples) = (place(from), place(to), place(self.first.saturating_add(self.samples)).max(1));
        let start = from.checked_div(samples).unwrap_or_default();
        let mut at = start.saturating_mul(samples);
        for count in counts.iter_mut().skip(start) {
            if at >= to {
                break;
            }
            let next = at.saturating_add(samples);
            let inside = u32::try_from(next.min(to).saturating_sub(at.max(from))).unwrap_or_default();
            *count = count.saturating_add(inside.saturating_mul(self.weight));
            at = next;
        }
    }
}

/// 多角形 `polygons` の触れうる画素の範囲。
///
/// # 契約
/// - 拒む: 点が無ければ `None`
/// - 後: どの点も中か縁にある画素の範囲。0 より前は入れない @kani(d2d_masks_fill_squares)
///
/// 篩型で絞らない: 点はどの値でも
#[flux_rs::spec(fn(&[Vec<[i32; 2]>]) -> Option<Area>)]
pub(super) fn reach(polygons: &[Vec<Mark>]) -> Option<Area> {
    let mut points = polygons.iter().flatten();
    let [x, y] = *points.next()?;
    let [left, top, right, bottom] = points.fold([x, y, x, y], |[left, top, right, bottom], [x, y]| [left.min(*x), top.min(*y), right.max(*x), bottom.max(*y)]);
    let first = |at: i32| (at >> 4).max(0).cast_unsigned();
    let last = |at: i32| (at >> 4).saturating_add(1).max(0).cast_unsigned();
    Some(Area { left: first(left), top: first(top), right: last(right), bottom: last(bottom) })
}

impl Mask {
    /// 多角形 `polygons` (終わりの点は始めの点へつながる) を、画素の範囲 `area` の中で塗る表。
    ///
    /// # 契約
    /// - 後: 縁の間の点を、`winding` なら巻き数が 0 でない所、そうでなければ奇数の所だけ数えた割合 @kani(d2d_masks_fill_squares) @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 点と範囲はどの値でも
    #[flux_rs::spec(fn(&[Vec<[i32; 2]>], bool, bool, Area) -> Mask)]
    pub(super) fn new(polygons: &[Vec<Mark>], winding: bool, smooth: bool, area: Area) -> Mask {
        let samples: i64 = if smooth { 8 } else { 1 };
        let mut edges: Vec<Edge> = polygons.iter().flat_map(|points| {
            let next = points.iter().skip(1).chain(points.first());
            points.iter().zip(next).filter_map(|(from, to)| Edge::new(*from, *to, samples))
        }).collect();
        edges.sort_by_key(|edge| edge.first);
        let [width, _] = area.sides();
        let place = |at: u32| i64::from(at).saturating_mul(samples);
        let row = Row { first: place(area.left), length: place(width), samples, weight: if smooth { 1 } else { 64 } };
        let mut waiting = edges.into_iter().peekable();
        let (mut active, mut crossings): (Vec<Edge>, Vec<(i64, i32)>) = (Vec::new(), Vec::new());
        let mut levels = Vec::new();
        for y in area.top..area.bottom {
            let mut counts = vec![0_u32; crate::guest::host_len(width)];
            for at in place(y)..place(y).saturating_add(samples) {
                while let Some(edge) = waiting.next_if(|edge| edge.first <= at) {
                    active.push(edge);
                }
                active.retain(|edge| at < edge.end);
                crossings.clear();
                crossings.extend(active.iter().map(|edge| (edge.crossing(at), edge.turn)));
                crossings.sort_unstable();
                let mut turns = 0_i32;
                for ((from, turn), (to, _)) in crossings.iter().zip(crossings.iter().skip(1)) {
                    turns = turns.wrapping_add(*turn);
                    if if winding { turns != 0 } else { turns & 1 != 0 } {
                        row.add((*from, *to), &mut counts);
                    }
                }
            }
            levels.extend(counts.into_iter().map(level));
        }
        Mask { area, levels }
    }

    /// 表の範囲。
    ///
    /// # 契約
    /// - 後: 作ったときの範囲
    pub(super) const fn area(&self) -> Area {
        self.area
    }

    /// 画素 (`x`, `y`) を覆う割合。
    ///
    /// # 契約
    /// - 後: 表の割合。範囲の外は 0 @kani(d2d_masks_fill_squares)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は 0)
    #[flux_rs::spec(fn(&Self, u32, u32) -> u8)]
    pub(super) fn level(&self, x: u32, y: u32) -> u8 {
        let [width, _] = self.area.sides();
        let (Some(across), Some(down)) = (x.checked_sub(self.area.left), y.checked_sub(self.area.top)) else { return 0 };
        if across >= width {
            return 0;
        }
        let at = crate::guest::host_len(down).saturating_mul(crate::guest::host_len(width)).saturating_add(crate::guest::host_len(across));
        self.levels.get(at).copied().unwrap_or_default()
    }
}
