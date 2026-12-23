//! 遠くまで伸びる曲線の輪郭を、塗れる範囲の帯で切る (guest/d2dshape.golden の edge.odd の行)。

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
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
#[flux_rs::spec(fn([Real; 2], bool) -> [Real; 2])]
#[must_use]
pub const fn turned([x, y]: Point, down: bool) -> Point {
    if down { [y, x] } else { [x, y] }
}

/// 点 `from` からの曲線 `curve` を分けた、続く点の並び。
///
/// # 契約
/// - 後: 離れ方が四分の一画素に入る点と、終わりの点 @test(sake::guests d2dshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 2], [[Real; 2]; 3]) -> Vec<[Real; 2]>)]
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
        at = points.last().copied().unwrap_or(at);
    }
    points
}

/// 輪郭 `contour` の、一方の向き (`down` なら縦) が大きさ `most` の帯を出る曲線を線に分け、始めの点まで閉じた線の並び。
///
/// # 契約
/// - 拒む: 分けた点に有限でない点があれば `None`
/// - 後: 帯の中の曲線はそのまま、帯の片側だけにある曲線は一本の直線 @test(sake::guests d2dshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Contour, bool, Real) -> Option<Vec<Piece>>)]
fn opened(contour: &Contour, down: bool, most: Real) -> Option<Vec<Piece>> {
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
                if along.iter().all(|at| at.abs().at_most(most)) {
                    pieces.push(*piece);
                } else if along.iter().all(|at| at.below(-most)) || along.iter().all(|at| most.below(*at)) {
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
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 2], [Real; 2], bool, Real) -> [Real; 2])]
fn crossed(from: Point, to: Point, down: bool, bound: Real) -> Point {
    let ([x, a], [y, b]) = (turned(from, down), turned(to, down));
    turned([bound, ((b - a) * bound + (a * y - b * x)) / (y - x)], down)
}

/// 始めの点 `start` から続く線 `pieces` の、一方の向き (`down` なら縦) が `bound` の内側 (`high` なら以下、他は以上) にある部分。
///
/// # 契約
/// - 後: 外の線を除き、横切る所に点を足した線。始めの点は最後の線の終わり @test(sake::guests d2dshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(([Real; 2], Vec<Piece>), bool, Real, bool) -> ([Real; 2], Vec<Piece>))]
fn trimmed((start, pieces): (Point, Vec<Piece>), down: bool, bound: Real, high: bool) -> (Point, Vec<Piece>) {
    let inside = |point: Point| {
        let [along, _] = turned(point, down);
        if high { along.at_most(bound) } else { bound.at_most(along) }
    };
    let (mut kept, mut from, mut last) = (Vec::new(), start, start);
    for piece in pieces {
        let to = piece.last();
        let cross = Piece::Line(crossed(from, to, down, bound));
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

/// 輪郭 `contours` を、横と縦の大きさが `most` の範囲で切った輪郭。
///
/// # 契約
/// - 後: 塗る輪郭の範囲の中の部分。線の無くなった輪郭は無い。分けた点に有限でない点があれば空 @test(sake::guests d2dshape::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Vec<Contour>, Real) -> Vec<Contour>)]
#[must_use]
pub fn held(mut contours: Vec<Contour>, most: Real) -> Vec<Contour> {
    for down in [false, true] {
        let mut kept = Vec::new();
        for contour in contours {
            let Some(pieces) = opened(&contour, down, most) else { return Vec::new() };
            let low = trimmed((contour.start, pieces), down, -most, false);
            let (start, pieces) = trimmed(low, down, most, true);
            if !pieces.is_empty() {
                kept.push(Contour { start, pieces, marks: Vec::new(), closed: true, filled: contour.filled });
            }
        }
        contours = kept;
    }
    contours
}

/// 遠い点が、どれも同じ対角線の上にあるか。
///
/// # 契約
/// - 後: 横か縦の大きさが `most` 以上の点があり、その全てが同じ向きの対角線の上にあれば `true` @kani(d2d_strips_hold_points)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[[Real; 2]], Real) -> bool)]
#[must_use]
pub fn diagonal(points: &[Point], most: Real) -> bool {
    let far = |point: &Point| point.iter().any(|at| most.at_most(at.abs()));
    let same = |[x, y]: &Point| (x.abs() == y.abs()).then(|| x.below(Real::ZERO) == y.below(Real::ZERO));
    let first = points.iter().find(|point| far(point)).and_then(same);
    first.is_some() && points.iter().all(|point| !far(point) || same(point) == first)
}
