//! 図形の面積と長さ (ID2D1Geometry::ComputeArea と ComputeLength、guest/d2dmeasure.golden)。
//!
//! どちらも単精度で計算する。面積は、Windows と最下位まで合う順が分かった形だけを答える: 長方形の図形は元の辺の積に
//! 行列式の大きさを掛け、三角形の道は移した点の二辺の外積の半分。長さは直線だけの輪郭の、移した点の間の長さの和。

use crate::cover::moved;
use crate::figure::fence::Figure;
use crate::figure::{Contour, Kind, Outline, Piece, Point};
use crate::matrix::Matrix;
use crate::real::Real;

/// 塗る所の面積。順の分からない形と有限でない値は `None`。
///
/// # 契約
/// - 拒む: 変換や集まりの図形、曲線の形、二つ以上の塗る輪郭、四つ以上の点の道
/// - 後: 塗る線が二本より少なければ 0、長方形は辺の積に行列式の大きさを掛けた値、三角形は外積の半分の大きさ @test(sake_vector::figure::measure::tests) @test(sake::guests d2dmeasure::the_default_host_matches_windows)
#[must_use]
pub fn area(figure: &Figure, world: Matrix) -> Option<Real> {
    let outline = plain(figure)?;
    let mut filled = outline.contours.iter().filter(|contour| contour.filled);
    let Some(contour) = filled.next() else { return Some(Real::ZERO) };
    if filled.next().is_some() {
        return None;
    }
    let found = match outline.kind {
        Kind::Rectangle([left, top, right, bottom]) => ((right - left) * (bottom - top)).abs() * determinant(world).abs(),
        Kind::Path => spanned(contour, world)?,
        Kind::Round(..) | Kind::Segment => return None,
    };
    found.is_finite().then_some(found)
}

/// 輪郭の線の長さの和。曲線と変換のある図形と有限でない値は `None`。
///
/// # 契約
/// - 拒む: 曲線の線と、変換のある図形
/// - 後: 塗らない輪郭も含めて、閉じた輪郭は始めの点へ戻る線も数え、図の順に一つの和に足す @test(sake_vector::figure::measure::tests) @test(sake::guests d2dmeasure::the_default_host_matches_windows)
#[must_use]
pub fn length(figure: &Figure, world: Matrix) -> Option<Real> {
    let mut sum = Real::ZERO;
    for (outline, stages) in &figure.parts {
        if !stages.is_empty() {
            return None;
        }
        for contour in &outline.contours {
            sum = followed(sum, contour, world)?;
        }
    }
    sum.is_finite().then_some(sum)
}

/// 二本までの直線の道の、移した点が囲む面積。
fn spanned(contour: &Contour, world: Matrix) -> Option<Real> {
    let mut ends = Vec::new();
    for piece in &contour.pieces {
        let Piece::Line(to) = *piece else { return None };
        ends.push(moved(world, to));
    }
    let [x, y] = moved(world, contour.start);
    match (ends.first(), ends.get(1), ends.len()) {
        (_, _, 0 | 1) => Some(Real::ZERO),
        (Some(&[across, down]), Some(&[right, low]), 2) => {
            let ([ax, ay], [bx, by]) = ([across - x, down - y], [right - x, low - y]);
            Some((ax * by - ay * bx).abs() * Real::HALF)
        }
        _ => None,
    }
}

/// 和 `sum` に、輪郭 `contour` の移した線の長さを順に足す。
fn followed(mut sum: Real, contour: &Contour, world: Matrix) -> Option<Real> {
    let first = moved(world, contour.start);
    let mut at = first;
    for piece in &contour.pieces {
        let Piece::Line(to) = *piece else { return None };
        let to = moved(world, to);
        sum = sum + distance(at, to);
        at = to;
    }
    Some(if contour.closed { sum + distance(at, first) } else { sum })
}

fn distance([x, y]: Point, [across, down]: Point) -> Real {
    let (dx, dy) = (across - x, down - y);
    (dx * dx + dy * dy).root()
}

fn determinant([xx, xy, yx, yy, _, _]: Matrix) -> Real {
    xx * yy - xy * yx
}

/// 変換の無い一つだけの輪郭の図形の、その輪郭。
const fn plain(figure: &Figure) -> Option<&Outline> {
    match figure.parts.as_slice() {
        [(outline, stages)] if stages.is_empty() => Some(outline),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
