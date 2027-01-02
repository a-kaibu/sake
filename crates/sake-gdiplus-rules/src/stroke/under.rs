//! 回転や傾きや縦横で違う拡大の変換の下の線。ワールドの単位の太さは変換の小さい方の伸びで一画素の線かを決め、
//! 太い線はワールドの座標で太らせた四角を変換で移す。

use super::{Nib, THIN, outline, spot, stroke};
use crate::Point;
use crate::clip::Block;
use crate::matrix::Matrix;
use crate::paint::area::{Reach, sighted, too_large};
use crate::paint::cover::Cover;
use crate::paint::shape::Shape;
use sake_geom::Size;
use sake_vector::real::Real;

/// 変換の一次の部分が、長さを伸ばす倍率 (特異値) の小さい方と大きい方。
///
/// # 契約
/// - 後: 上の組 @proptest(sake_gdiplus_rules::stroke::tests::the_stretches_of_a_scale_are_its_factors)
#[must_use]
pub fn stretches(by: &Matrix) -> (Real, Real) {
    let [a, b, c, d, ..] = by.elements();
    let total = a * a + b * b + c * c + d * d;
    let lean = a * a + b * b - c * c - d * d;
    let cross = a * c + b * d;
    let spread = (lean * lean + Real::from_int(4) * cross * cross).root();
    (((total - spread) * Real::HALF).larger(Real::ZERO).root(), ((total + spread) * Real::HALF).root())
}

/// 変換 `by` (移動は長さの単位) の下で、長さの単位の端 `ends` の線をペン `nib` で引くと届く所と、その画素を全て含む
/// 画素の長方形。長さ 1 は `dots` 画素。
///
/// # 契約
/// - 前: 絵の幅と高さは 2^31 より小さい (絵を作る関数が負の大きさを拒む) @caller
/// - 後: 上の組。一画素の線は移した端の線と同じ @test(sake::guests gdiptline::the_default_host_matches_windows)
#[must_use]
pub fn under(ends: [Point; 2], nib: Nib, by: &Matrix, (dots, smoothing): (Real, u32), size: Size<u32>) -> (Reach, Block) {
    let moved = ends.map(|end| by.point(end));
    let (least, most) = if nib.scales { stretches(by) } else { (Real::ONE, Real::ONE) };
    let thickness = nib.thickness * least;
    // ワールドの単位の太さは、大きい方の伸びでも一画素の太さなら移した端の線、そうでなく小さい方の伸びで
    // 一画素以下なら装置の一画素の幅の四角を塗る。他はワールドで太らせる (guest/gdiptline.c)
    let narrow = !nib.scales || (nib.thickness * most).at_most(THIN);
    if narrow {
        let nib = Nib { thickness: if nib.scales { thickness } else { nib.thickness }, ..nib };
        return (stroke(moved, nib, (dots, smoothing), size), super::reached(moved, nib, dots));
    }
    if thickness.at_most(Real::ONE) {
        let device = moved.map(|end| Point { x: end.x * dots, y: end.y * dots });
        let Some(corners) = outline(device, [Real::HALF, -Real::HALF], Real::ONE) else { return (Reach::Outside, Block::covering([Real::ZERO; 4])) };
        return (Reach::Touches(Some(Cover::Shape(Shape::of(&corners.map(spot), smoothing)))), super::reached(moved, nib, dots));
    }
    let Some(corners) = outline(ends, [nib.width * Real::HALF, nib.width * Real::HALF - nib.width], Real::ONE).filter(|_| nib.widens) else { return (Reach::Touches(None), Block::covering([Real::ZERO; 4])) };
    let corners = corners.map(|corner| {
        let Point { x, y } = by.point(corner);
        Point { x: x * dots, y: y * dots }
    });
    let xs = corners.map(|corner| corner.x);
    let ys = corners.map(|corner| corner.y);
    let [left, top] = [xs, ys].map(|line| line.into_iter().fold(Real::from_bits(0x7f7f_ffff), Real::smaller));
    let [right, bottom] = [xs, ys].map(|line| line.into_iter().fold(Real::from_bits(0xff7f_ffff), Real::larger));
    let one = Real::ONE;
    let block = Block::covering([left - one, top - one, right + one, bottom + one]);
    let bounds = [left, top, right - left, bottom - top];
    let reach = if bounds.into_iter().any(too_large) {
        Reach::TooLarge
    } else if !sighted(bounds, size) {
        Reach::Outside
    } else {
        Reach::Touches(Some(Cover::Shape(Shape::of(&corners.map(spot), smoothing))))
    };
    (reach, block)
}

/// 変換 `by` の下で、ペン `nib` の線が一画素の線になるか。折れ線の角は、この太さのときだけ辺ごとの線を重ねた形になる。
///
/// # 契約
/// - 後: 装置の太さの大きい方が 1.5 画素以下か @proptest(sake_gdiplus_rules::stroke::tests::a_thin_pen_is_cosmetic_under_the_identity)
#[must_use]
pub fn cosmetic(nib: Nib, by: &Matrix) -> bool {
    let (_, most) = stretches(by);
    let thickness = if nib.scales { nib.thickness * most } else { nib.thickness };
    thickness.at_most(THIN)
}

/// 変換 `by` で装置へ移した点の線を引くペン `nib`。一画素の線 ([`cosmetic`]) にだけ使う。
///
/// # 契約
/// - 後: 太さは拡大が縦横同じならその倍、違えば小さい方の伸びの倍。太さを変換で変えないペンは `nib` のまま @proptest(sake_gdiplus_rules::stroke::tests::the_identity_keeps_the_nib)
#[must_use]
pub fn placed_nib(nib: Nib, by: &Matrix) -> Nib {
    match by.uniform() {
        Some((scale, _)) => nib.magnified(scale),
        None if nib.scales => Nib { thickness: nib.thickness * stretches(by).0, ..nib },
        None => nib,
    }
}
