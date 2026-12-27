//! 遠くまで伸びる曲線の輪郭を、塗れる範囲の帯で切る (guest/d2dshape.golden の edge.odd の行)。

use sake_num::{Absent, OrAbsent as _};

use super::figure::{Contour, Piece, Point, same};
use super::smooth::divided;
use crate::real::Real;

#[cfg(kani)]
mod proofs;

/// 遠くの曲線を線に分けるときの、離れ方の限り。
const LOOSE: Real = Real::of(0.25);

/// 点の横か、`down` なら縦。
///
/// # 契約
/// - 後: 一方の向きの座標と、もう一方の座標 @kani(d2d_strips_hold_points)
#[must_use]
pub const fn turned([x, y]: Point, down: bool) -> Point {
    if down { [y, x] } else { [x, y] }
}

/// 点 `from` からの曲線 `curve` を分けた、続く点の並び。
///
/// # 契約
/// - 後: 離れ方が四分の一画素に入る点と、終わりの点 @test(sake::guests d2dshape::the_default_host_matches_windows)
fn loosened(from: Point, [first, second, to]: [Point; 3]) -> Vec<Point> {
    divided([from, first, second, to], LOOSE).into_iter().map(|(point, _)| point).chain([to]).collect()
}

/// 輪郭 `contour` の曲線を全て線に分けた、始めの点からの点の並び。
///
/// # 契約
/// - 後: 直線は終わりの点、曲線は [`divided`] の点 @test(sake::guests d2dshape::the_default_host_matches_windows)
#[must_use]
pub fn polygon(contour: &Contour) -> Vec<Point> {
    let mut points = vec![contour.start];
    let mut at = contour.start;
    for piece in &contour.pieces {
        match piece {
            Piece::Line(to) => points.push(*to),
            Piece::Curve(curve) => points.extend(loosened(at, *curve)),
        }
        at = points.last().copied().absent(Absent::Empty, at);
    }
    points
}

/// 一方の向きの、下の縁と上の縁の間。
#[derive(Clone, Copy)]
struct Band {
    /// 下の縁。
    low: Real,
    /// 上の縁。
    high: Real,
}

/// 線が縁を横切る点の求め方。塗りと線はこの二つの丸めが違う (guest/d2dshape.golden と guest/d2dlayer.golden)。
#[derive(Clone, Copy)]
enum Crossing {
    /// 両端の積の差を、長さで割る。
    Weighted,
    /// 始めの点から、縁までの割合だけ進む。
    Stepped,
}

/// 輪郭 `contour` の、一方の向き (`down` なら縦) が帯 `band` を出る曲線を線に分け、始めの点まで閉じた線の並び。
///
/// # 契約
/// - 拒む: 分けた点に有限でない点があれば `None`
/// - 後: 帯の中の曲線はそのまま、帯の片側だけにある曲線は一本の直線 @test(sake::guests d2dshape::the_default_host_matches_windows)
fn opened(contour: &Contour, down: bool, Band { low, high }: Band) -> Option<Vec<Piece>> {
    let (mut pieces, mut at) = (Vec::new(), contour.start);
    for piece in &contour.pieces {
        match piece {
            Piece::Line(to) => {
                pieces.push(*piece);
                at = *to;
            }
            Piece::Curve([first, second, to]) => {
                let along = [at, *first, *second, *to].map(|point| {
                    let [along, _] = turned(point, down);
                    along
                });
                if along.iter().all(|at| low.at_most(*at) && at.at_most(high)) {
                    pieces.push(*piece);
                } else if along.iter().all(|at| at.below(low)) || along.iter().all(|at| high.below(*at)) {
                    pieces.push(Piece::Line(*to));
                } else {
                    let points = loosened(at, [*first, *second, *to]);
                    if points.iter().flatten().any(|at| !at.is_finite()) {
                        return None;
                    }
                    pieces.extend(points.into_iter().map(Piece::Line));
                }
                at = *to;
            }
        }
    }
    if !same(at, contour.start) {
        pieces.push(Piece::Line(contour.start));
    }
    Some(pieces)
}

/// 点 `from` から `to` への線が、一方の向き (`down` なら縦) で `bound` を横切る点。
///
/// # 契約
/// - 後: 横切る点。計算があふれれば有限でない @test(sake::guests d2dshape::the_default_host_matches_windows)
fn crossed(from: Point, to: Point, down: bool, bound: Real, crossing: Crossing) -> Point {
    let ([x, a], [y, b]) = (turned(from, down), turned(to, down));
    let other = match crossing {
        Crossing::Weighted => ((b - a) * bound + (a * y - b * x)) / (y - x),
        Crossing::Stepped => a + (b - a) * ((bound - x) / (y - x)),
    };
    turned([bound, other], down)
}

/// 始めの点 `start` から続く線 `pieces` の、一方の向き (`down` なら縦) が `bound` の内側 (`high` なら以下、他は以上) にある部分。
///
/// # 契約
/// - 後: 外の線を除き、横切る所に点を足した線。始めの点は最後の線の終わり @test(sake::guests d2dshape::the_default_host_matches_windows)
fn trimmed((start, pieces): (Point, Vec<Piece>), down: bool, (bound, crossing): (Real, Crossing), high: bool) -> (Point, Vec<Piece>) {
    let inside = |point: Point| {
        let [along, _] = turned(point, down);
        if high { along.at_most(bound) } else { bound.at_most(along) }
    };
    let (mut kept, mut from, mut last) = (Vec::new(), start, start);
    for piece in pieces {
        let to = piece.last();
        let cross = Piece::Line(crossed(from, to, down, bound, crossing));
        let made = match (inside(from), inside(to)) {
            (true, true) => [Some(piece), None],
            (true, false) => [Some(cross), None],
            (false, true) => [Some(cross), Some(Piece::Line(to))],
            (false, false) => [None, None],
        };
        for piece in made.into_iter().flatten() {
            last = piece.last();
            kept.push(piece);
        }
        from = to;
    }
    (last, kept)
}

/// 輪郭 `contours` の、一方の向き (`down` なら縦) が帯 `band` の中にある部分。
///
/// # 契約
/// - 後: 塗る輪郭の帯の中の部分。線の無くなった輪郭は無い。分けた点に有限でない点があれば空 @test(sake::guests d2dshape::the_default_host_matches_windows)
fn banded(contours: Vec<Contour>, down: bool, band: Band, crossing: Crossing) -> Vec<Contour> {
    let mut kept = Vec::new();
    for contour in contours {
        let Some(pieces) = opened(&contour, down, band) else { return Vec::new() };
        let low = trimmed((contour.start, pieces), down, (band.low, crossing), false);
        let (start, pieces) = trimmed(low, down, (band.high, crossing), true);
        if !pieces.is_empty() {
            kept.push(Contour { start, pieces, marks: Vec::new(), closed: true, filled: contour.filled });
        }
    }
    kept
}

/// 輪郭 `contours` を、横と縦の大きさが `most` の範囲で切った輪郭。
///
/// # 契約
/// - 後: 横、縦の順に [`banded`] で切った輪郭 @test(sake::guests d2dshape::the_default_host_matches_windows)
#[must_use]
pub fn held(contours: Vec<Contour>, most: Real) -> Vec<Contour> {
    let band = Band { low: -most, high: most };
    banded(banded(contours, false, band, Crossing::Weighted), true, band, Crossing::Weighted)
}

/// 覆う図形の輪郭 `contours` を、中身の範囲 (左、上、右、下) で切った輪郭。`curved` なら曲線を持つ図形の切り方。
///
/// # 契約
/// - 後: 曲線を持つ図形は横、縦の順に縁までの割合で、直線だけの図形は縦、横の順に積の差で切る @test(sake::guests d2dlayer::the_default_host_matches_windows)
#[must_use]
pub fn kept_within(contours: Vec<Contour>, [left, top, right, bottom]: [Real; 4], curved: bool) -> Vec<Contour> {
    let across = Band { low: left, high: right };
    let down = Band { low: top, high: bottom };
    if curved {
        banded(banded(contours, false, across, Crossing::Stepped), true, down, Crossing::Stepped)
    } else {
        banded(banded(contours, true, down, Crossing::Weighted), false, across, Crossing::Weighted)
    }
}

/// 遠い点が、どれも同じ対角線の上にあるか。
///
/// # 契約
/// - 後: 横か縦の大きさが `most` 以上の点があり、その全てが同じ向きの対角線の上にあれば `true` @kani(d2d_strips_hold_points)
#[must_use]
pub fn diagonal(points: &[Point], most: Real) -> bool {
    let far = |point: &Point| point.iter().any(|at| most.at_most(at.abs()));
    let same = |[x, y]: &Point| (x.abs() == y.abs()).then(|| x.below(Real::ZERO) == y.below(Real::ZERO));
    let first = points.iter().find(|point| far(point)).and_then(same);
    first.is_some() && points.iter().all(|point| !far(point) || same(point) == first)
}

#[cfg(test)]
mod tests;
