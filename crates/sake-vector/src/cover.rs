//! 描く形が画素を覆う割合と、変換した長方形の置き方。
//!
//! 縁は 1/256 画素に丸めてから、滑らかに描くときは一画素を 8 x 8 に分けた点、そうでなければ画素の真ん中が中にあるかで決まる
//! (guest/d2dpaint.golden の fill.*・transform.*・dots.* の行)。

use sake_save::Save;
use super::form::DPI;
use super::image::Area;
use sake_raster::division::{ceil_div, floor_div};
use super::matrix::Matrix;
use crate::real::Real;

#[cfg(kani)]
mod proofs;

/// 縁を切る、画素の座標の大きさの限り。
const GUARD: Real = Real::of(524_287.0);
/// 縁を丸める一画素の段の数。
const STEPS: Real = Real::of(256.0);
/// 滑らかに描くときの、一方の向きの一画素の点の数。
const SAMPLES: i32 = 8;

/// 長方形の左、上、右、下 (またはそれと同じ順の四つの縁)。
pub type Edges = [Real; 4];

/// 変換 `matrix` の後に、一インチの点の数 `dots` で画素に直す行列。
///
/// # 契約
/// - 後: 横の要素に `dots` の横 / 96、縦の要素に縦 / 96 を掛けた行列 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[must_use]
pub fn device([xx, xy, yx, yy, x, y]: Matrix, dots: [Real; 2]) -> Matrix {
    let [across, down] = dots.map(|dots| dots / DPI);
    [xx * across, xy * down, yx * across, yy * down, x * across, y * down]
}

/// 点 (`x`, `y`) を `matrix` で移した点。
///
/// # 契約
/// - 後: 行列を掛けて移動を足した点 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[must_use]
pub fn moved([xx, xy, yx, yy, dx, dy]: Matrix, [x, y]: [Real; 2]) -> [Real; 2] {
    [x * xx + y * yx + dx, x * xy + y * yy + dy]
}

/// 行列が横と縦の向きを保つか、入れ替えるか (傾けないか)。
///
/// # 契約
/// - 後: 斜めの要素がどちらも 0 か、対角の要素がどちらも 0 なら `true` @kani(d2d_upright_matrices)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[must_use]
pub const fn upright([xx, xy, yx, yy, _, _]: Matrix) -> bool {
    (xy.is_zero() && yx.is_zero()) || (xx.is_zero() && yy.is_zero())
}

/// 長方形 `rect` の四つの角を `matrix` で移した点を囲む長方形。
///
/// # 契約
/// - 後: 移した角の最も小さい横と縦、最も大きい横と縦 @test(sake::guests d2dpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[must_use]
pub fn bounds(matrix: Matrix, [left, top, right, bottom]: Edges) -> Edges {
    let [x, y] = moved(matrix, [left, top]);
    [[right, top], [right, bottom], [left, bottom]].into_iter().fold([x, y, x, y], |[left, top, right, bottom], corner| {
        let [x, y] = moved(matrix, corner);
        [x.smaller(left), y.smaller(top), x.larger(right), y.larger(bottom)]
    })
}

/// GDI の測り方の字の下線と取り消し線を置く、画素の長方形。
///
/// # 契約
/// - 後: 画素に直した縁をそれぞれ最も近い画素の境 (半分は大きい方) に寄せ、高さは一画素以上にする @test(sake::guests d2dgdilayout::the_default_host_matches_windows)
/// - 後: 斜めの行列か、数が一つでも有限でなければ `None`
///
/// 篩型で絞らない: 数はどの値でも (有限でなければ `None`)
#[must_use]
pub fn hinted(matrix: Matrix, rect: Edges) -> Option<Edges> {
    if !upright(matrix) || !rect.iter().chain(&matrix).all(|value| value.is_finite()) {
        return None;
    }
    let [left, top, right, bottom] = bounds(matrix, rect).map(|edge| Real::from_int((edge + Real::HALF).floored()));
    Some([left, top, right, bottom.larger(top + Real::ONE)])
}

/// `value` 以上の最小の整数。
#[must_use]
pub fn raised(value: Real) -> i32 {
    (-value).floored().saturating_neg()
}

/// 覆う割合を持つ長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Cover {
    /// 左、上、右、下の、中にある最初の点と、後の最初の点の番号。
    #[save(1)]
    edges: [i32; 4],
    /// 一方の向きの一画素の点の数。
    #[save(2)]
    samples: i32,
}

impl Cover {
    /// 画素の座標の長方形 `bounds` を、滑らかに (`smooth`) か画素ごとに塗る形。
    ///
    /// # 契約
    /// - 前: `bounds` は有限の数で、左と上が右と下より大きくない @caller
    /// - 後: 縁を 1/256 画素に丸め、滑らかなら 1/16 画素に切り上げて一つ戻した所からの 1/8 画素ごとの点、画素ごとなら真ん中が中にある画素 @kani(d2d_cover_edges) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (大き過ぎる縁は [`GUARD`] で切る)
    #[must_use]
    pub fn new(bounds: Edges, smooth: bool) -> Cover {
        let edges = bounds.map(|edge| ceil_div((edge.larger(-GUARD).smaller(GUARD) * STEPS).nearest(), 16));
        if smooth {
            Cover { edges: edges.map(|edge| ceil_div(edge.saturating_sub(1).saturating_mul(SAMPLES), 16)), samples: SAMPLES }
        } else {
            Cover { edges: edges.map(|edge| ceil_div(edge.saturating_sub(8), 16)), samples: 1 }
        }
    }

    /// 点のある画素の範囲。
    ///
    /// # 契約
    /// - 後: 中の点を一つでも持つ画素を全て入れた範囲。0 より前の画素は入れない @kani(d2d_cover_levels)
    #[must_use]
    pub fn area(&self) -> Area {
        let [left, top, right, bottom] = self.edges;
        let first = |edge: i32| floor_div(edge, self.samples).max(0).cast_unsigned();
        let last = |edge: i32| ceil_div(edge, self.samples).max(0).cast_unsigned();
        Area { left: first(left), top: first(top), right: last(right), bottom: last(bottom) }
    }

    /// 画素 (`x`, `y`) を覆う割合 (255 で全て)。
    ///
    /// # 契約
    /// - 後: 中の点の割合を 256 段のバイトにした数。全てなら 255、一つも無ければ 0 @kani(d2d_cover_levels) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は 0)
    #[must_use]
    pub fn level(&self, x: u32, y: u32) -> u8 {
        let [left, top, right, bottom] = self.edges;
        let inside = |at: u32, first: i32, last: i32| {
            let start = at.min(i32::MAX.cast_unsigned()).cast_signed().saturating_mul(self.samples);
            last.min(start.saturating_add(self.samples)).saturating_sub(first.max(start)).max(0).cast_unsigned()
        };
        let count = inside(x, left, right).saturating_mul(inside(y, top, bottom));
        let all = if self.samples == SAMPLES { count } else { count.saturating_mul(64) };
        let [_, level, ..] = all.min(64).saturating_mul(1020).saturating_add(128).to_le_bytes();
        level
    }
}

#[cfg(test)]
mod tests;
