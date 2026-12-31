//! 囲む色が点ごとに違う道のグラデーションの筆の画素の色 (guest/gdippgf.golden・gdippgm.golden・gdippgn.golden)。
//! 中心と辺の二点の三角形ごとに、行の左右の端で三つの頂の色の割合を決め、行の中はそれを単精度で足して進める。

use std::ops::Range;

use sake_geom::Point as Pixel;
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

use crate::Point;
use crate::paint::radial::{plain, weighted};
use crate::path_gradient::PathGradient;

#[cfg(test)]
mod tests;

/// 扱う頂の座標の大きさの最大 (画素)。これを超える筆は引き受けない。
const FARTHEST: i32 = 1 << 20;

/// これより小さい不透明度の画素は透明。単精度の 1.0 と次の値の差。
const CLEAR: u32 = 0x3400_0000;

/// 三角形の辺。座標は 1/16 画素を単位にした整数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    /// 始まりの点。
    from: Pixel<i32>,
    /// 終わりの点。
    to: Pixel<i32>,
    /// 三角形の中の何番目の辺か。始まりの頂の番号。
    corner: usize,
}

/// 行の端の、列と二つ目・三つ目の頂の色の割合。
#[derive(Clone, Copy)]
struct End {
    /// 列 (画素)。
    column: i32,
    /// 二つ目と三つ目の頂の色の割合。
    shares: [Real; 2],
}

/// 中心と辺の二点を結ぶ三角形。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Triangle {
    /// 中心・辺の始まり・辺の終わりの、不透明度を掛けた色。
    colors: [[Real; 4]; 3],
    /// 画素の行に掛かる辺。
    edges: Vec<Edge>,
}

/// 画素ごとの色を引ける形にした筆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gouraud {
    /// 辺ごとの三角形。後の三角形が上に重なる。
    triangles: Vec<Triangle>,
}

/// 1/16 画素の値の画素の行。切り上げ。
const fn row_after(value: i32) -> i32 {
    value.saturating_add(15) >> 4
}

/// 頂の座標を 1/16 画素へ切り上げた点。GDI+ は 1/256 画素へ半分を足して切り下げてから切り上げる。遠すぎれば `None`。
fn corner_of(point: Point) -> Option<Pixel<i32>> {
    let snap = |value: Real| {
        let fine = (value * Real::of(16.0) * Real::of(16.0) + Real::of(0.5)).floored();
        let sixteenth = fine.saturating_add(15) >> 4;
        (sixteenth.unsigned_abs() <= FARTHEST.unsigned_abs().saturating_mul(16)).then_some(sixteenth)
    };
    Some(Pixel { x: snap(point.x)?, y: snap(point.y)? })
}

impl Edge {
    /// 掛かる画素の行。
    fn rows(&self) -> Range<i32> {
        row_after(self.from.y.min(self.to.y))..row_after(self.from.y.max(self.to.y))
    }

    /// 横に長い辺か。
    const fn flat(&self) -> bool {
        self.to.x.saturating_sub(self.from.x).unsigned_abs() > self.to.y.saturating_sub(self.from.y).unsigned_abs()
    }

    /// 長い方の向きの長さ (画素、切り下げ)。
    const fn length(&self) -> i32 {
        let across = self.to.x.saturating_sub(self.from.x).unsigned_abs();
        let down = self.to.y.saturating_sub(self.from.y).unsigned_abs();
        let longer = if across > down { across } else { down };
        (longer >> 4).cast_signed()
    }

    /// 掛かる行 `y` の端。列は辺と行の交点の切り上げで、割合は始まりからの長い方の向きの画素の数を長さで割った値。
    fn end(&self, y: i32) -> End {
        let wide = i64::from(self.to.x.saturating_sub(self.from.x));
        let tall = i64::from(self.to.y.saturating_sub(self.from.y));
        let past = i64::from(y.saturating_mul(16).saturating_sub(self.from.y));
        let over = i64::from(self.from.x).saturating_mul(tall).saturating_add(past.saturating_mul(wide));
        let under = tall.saturating_mul(16);
        let (over, under) = if under < 0 { (over.saturating_neg(), under.saturating_neg()) } else { (over, under) };
        let column = over.saturating_neg().div_euclid(under.max(1)).saturating_neg();
        let column = match i32::try_from(column) {
            Ok(column) => column,
            // 頂の座標は `FARTHEST` の中なので起こらない。
            Err(std::num::TryFromIntError { .. }) => 0,
        };
        let (at, start) = if self.flat() { (column, self.from.x >> 4) } else { (y, self.from.y >> 4) };
        let walked = Real::from_int(at.saturating_sub(start).saturating_abs()) / Real::from_int(self.length());
        let rest = Real::ONE - walked;
        let shares = match self.corner {
            0 => [walked, Real::ZERO],
            1 => [rest, walked],
            _ => [Real::ZERO, rest],
        };
        End { column, shares }
    }
}

/// 左の端 `left` と右の端 `right` の間の、列 `column` の割合。端の列なら端の値のまま。
fn between(column: i32, (left, right): (End, End)) -> [Real; 2] {
    let span = Real::from_int(right.column.saturating_sub(left.column));
    let ([near, far], [last_near, last_far]) = (left.shares, right.shares);
    if column == left.column {
        left.shares
    } else if column == right.column {
        right.shares
    } else if column.saturating_sub(left.column) <= right.column.saturating_sub(column) {
        let part = Real::from_int(column.saturating_sub(left.column)) / span;
        [(last_near - near) * part + near, (last_far - far) * part + far]
    } else {
        let part = Real::from_int(right.column.saturating_sub(column)) / span;
        [last_near - (last_near - near) * part, last_far - (last_far - far) * part]
    }
}

impl Triangle {
    /// 行 `y` の左右の端。二つの辺が掛からなければ `None`。
    fn ends(&self, y: i32) -> Option<(End, End)> {
        let mut crossing = self.edges.iter().filter(|edge| edge.rows().contains(&y));
        let (first, second) = (crossing.next()?.end(y), crossing.next()?.end(y));
        Some(if first.column > second.column { (second, first) } else { (first, second) })
    }

    /// 割合 `shares` の画素の、不透明度を掛けた色。
    fn color(&self, [near, far]: [Real; 2]) -> u32 {
        let [center, first, second] = self.colors;
        let mut mixed = [Real::ZERO; 4];
        for (((out, center), first), second) in mixed.iter_mut().zip(center).zip(first).zip(second) {
            *out = (first - center) * near + center + (second - center) * far;
        }
        let [alpha, red, green, blue] = mixed;
        let alpha = alpha.larger(Real::ZERO).smaller(Real::of(255.0));
        if alpha.below(Real::of(f32::from_bits(CLEAR))) {
            return 0;
        }
        let byte = |value: Real| {
            // 0 から 255 に切ってあるので一番下のバイトに入る。
            let [low, ..] = (value + Real::of(0.5)).floored().to_le_bytes();
            low
        };
        let cut = |value: Real| byte(value.larger(Real::ZERO).smaller(alpha));
        u32::from_le_bytes([cut(blue), cut(green), cut(red), byte(alpha)])
    }
}

impl Gouraud {
    /// 筆 `brush` の引ける形。点の並びから作り、変換・混ぜ方・倍率・光の強さの指定が既定で、塗り方が Clamp で、
    /// 画素の行に掛かる辺の長い方の向きが 1 画素以上でなければ `None` (ほかの形は測っていない)。
    ///
    /// # 契約
    /// - 後: 引ける筆なら、辺ごとの三角形 @proptest(sake_gdiplus_rules::paint::gouraud::tests::every_pixel_stays_within_its_alpha)
    #[must_use]
    pub fn new(brush: &PathGradient) -> Option<Gouraud> {
        if !plain(brush) {
            return None;
        }
        let last = *brush.surround.last()?;
        let around = |index: usize| brush.surround.get(index).copied().absent(Absent::PastEnd, last);
        let center = corner_of(brush.center)?;
        let points = brush.outline.iter().map(|point| corner_of(*point)).collect::<Option<Vec<_>>>()?;
        let mut triangles = Vec::new();
        for (index, near) in points.iter().enumerate() {
            let next = if index.saturating_add(1) < points.len() { index.saturating_add(1) } else { 0 };
            let far = *points.get(next)?;
            if brush.outline.get(index) == brush.outline.get(next) {
                continue;
            }
            let sides = [(center, *near), (*near, far), (far, center)];
            let edges: Vec<Edge> = sides.iter().enumerate().map(|(corner, (from, to))| Edge { from: *from, to: *to, corner }).filter(|edge| !edge.rows().is_empty()).collect();
            if edges.iter().any(|edge| edge.length() == 0) {
                return None;
            }
            let colors = [weighted(brush.color), weighted(around(index)), weighted(around(next))];
            triangles.push(Triangle { colors, edges });
        }
        Some(Gouraud { triangles })
    }

    /// 行 `y` の画素 `columns` の、不透明度を掛けた色。どの三角形にも入らない画素は 0。
    ///
    /// # 契約
    /// - 後: 列の数の色 @proptest(sake_gdiplus_rules::paint::gouraud::tests::every_pixel_stays_within_its_alpha)
    #[must_use]
    pub fn row(&self, y: u32, columns: Range<u32>) -> Vec<u32> {
        let mut pixels: Vec<u32> = columns.clone().map(|_| 0).collect();
        let (Ok(row), Ok(from), Ok(to)) = (i32::try_from(y), i32::try_from(columns.start), i32::try_from(columns.end)) else { return pixels };
        for triangle in &self.triangles {
            let Some((left, right)) = triangle.ends(row) else { continue };
            let (start, end) = (left.column.max(from), right.column.min(to));
            if start >= end {
                continue;
            }
            let ([mut near, mut far], [last_near, last_far]) = (between(start, (left, right)), between(end, (left, right)));
            let count = Real::from_int(end.saturating_sub(start));
            let (near_step, far_step) = ((last_near - near) / count, (last_far - far) / count);
            let (Ok(offset), Ok(length)) = (usize::try_from(start.saturating_sub(from)), usize::try_from(end.saturating_sub(start))) else { continue };
            for pixel in pixels.iter_mut().skip(offset).take(length) {
                *pixel = triangle.color([near, far]);
                near = near + near_step;
                far = far + far_step;
            }
        }
        pixels
    }
}
