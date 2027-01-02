//! 図形を囲む長方形 (ID2D1Geometry::GetBounds、guest/d2dgeombox.golden)。
//!
//! 曲線は、移した引き点が全ての端の点を囲む長方形の中にあるものだけを扱う。曲線は引き点の凸包の中にあるので、
//! 端を囲む長方形がそのまま答えになる。引き点が外へ出る曲線の極値は、Windows の単精度の計算の順が分かっていないので答えない。

use sake_num::{Absent, OrAbsent as _};

use crate::cover::{Edges, moved};
use crate::figure::fence::Figure;
use crate::figure::{Piece, Point};
use crate::matrix::{Matrix, product};
use crate::real::Real;

/// 塗る図が一つも無い図形の答え: 左と上は正の無限大、右と下は最大の有限の値。
pub const NOTHING: Edges = [INFINITY, INFINITY, MOST, MOST];
const INFINITY: Real = Real::from_bits(0x7F80_0000);
const MOST: Real = Real::of(f32::MAX);

/// 塗る輪郭の点に、内側の変換から `world` までを掛け合わせた行列を一度に掛けて囲む長方形。
///
/// # 契約
/// - 拒む: 有限でない点か、全ての端の点を囲む長方形の外へ出る引き点があれば `None`
/// - 後: 塗る輪郭が無ければ [`NOTHING`]、あれば端の点の最も小さい横と縦、最も大きい横と縦 @test(sake_vector::figure::extent::tests) @test(sake::guests d2dgeombox::the_default_host_matches_windows)
#[must_use]
pub fn extent(figure: &Figure, world: Matrix) -> Option<Edges> {
    let (mut found, mut pulls): (Option<Edges>, Vec<Point>) = (None, Vec::new());
    for (outline, stages) in &figure.parts {
        let composed = composed(stages, world);
        let place = |point: Point| moved(composed, point);
        for contour in outline.contours.iter().filter(|contour| contour.filled) {
            found = Some(widened(found, finite(place(contour.start))?));
            for piece in &contour.pieces {
                let to = match *piece {
                    Piece::Line(to) => to,
                    Piece::Curve([first, second, to]) => {
                        pulls.extend([place(first), place(second)]);
                        to
                    }
                };
                found = Some(widened(found, finite(place(to))?));
            }
        }
    }
    let edges = found.absent(Absent::Empty, NOTHING);
    pulls.into_iter().all(|pull| within(edges, pull)).then_some(edges)
}

/// 内側の変換から順の `stages` と `world` を掛け合わせた行列。外側から先に掛け合わせる (guest/d2dgeombox.golden)。
pub(super) fn composed(stages: &[Matrix], world: Matrix) -> Matrix {
    stages.iter().rev().fold(world, |outer, inner| product(*inner, outer))
}

fn finite(point: Point) -> Option<Point> {
    point.iter().all(|value| value.is_finite()).then_some(point)
}

/// 点 `at` が長方形の中 (縁を含む) にあるか。
const fn within([left, top, right, bottom]: Edges, [x, y]: Point) -> bool {
    left.at_most(x) && x.at_most(right) && top.at_most(y) && y.at_most(bottom)
}

/// 点 `end` まで広げた長方形。
const fn widened(found: Option<Edges>, [x, y]: Point) -> Edges {
    match found {
        Some([left, top, right, bottom]) => [left.smaller(x), top.smaller(y), right.larger(x), bottom.larger(y)],
        None => [x, y, x, y],
    }
}

#[cfg(test)]
mod tests;
