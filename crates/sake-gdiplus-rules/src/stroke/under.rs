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

/// 変換の一次の部分が、長さを伸ばす小さい方の倍率 (特異値の小さい方)。
///
/// # 契約
/// - 後: 上の倍率 @proptest(sake_gdiplus_rules::stroke::tests::the_least_stretch_of_a_scale_is_the_smaller_one)
#[must_use]
pub fn least_stretch(by: &Matrix) -> Real {
    let [a, b, c, d, ..] = by.elements();
    let total = a * a + b * b + c * c + d * d;
    let lean = a * a + b * b - c * c - d * d;
    let cross = a * c + b * d;
    let spread = (lean * lean + Real::from_int(4) * cross * cross).root();
    ((total - spread) * Real::HALF).larger(Real::ZERO).root()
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
    let least = if nib.scales { least_stretch(by) } else { Real::ONE };
    let thickness = nib.thickness * least;
    // ワールドの単位の太さは、大きい方の伸びでも一画素の太さなら移した端の線、そうでなく小さい方の伸びで
    // 一画素以下なら装置の一画素の幅の四角を塗る。他はワールドで太らせる (guest/gdiptline.c)
    let narrow = !nib.scales || (nib.thickness * most_stretch(by)).at_most(THIN);
    if narrow {
        let nib = Nib { thickness: if nib.scales { thickness } else { nib.thickness }, ..nib };
        return (stroke(moved, nib, (dots, smoothing), size), super::reached(moved, nib, dots));
    }
    if thickness.at_most(Real::ONE) {
        let device = moved.map(|end| Point { x: end.x * dots, y: end.y * dots });
        let Some(corners) = outline(device, Real::ONE, Real::ONE) else { return (Reach::Outside, Block::covering([Real::ZERO; 4])) };
        return (Reach::Touches(Some(Cover::Shape(Shape::of(&corners.map(spot), smoothing)))), super::reached(moved, nib, dots));
    }
    let Some(corners) = outline(ends, nib.width, Real::ONE).filter(|_| nib.widens) else { return (Reach::Touches(None), Block::covering([Real::ZERO; 4])) };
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

fn most_stretch(by: &Matrix) -> Real {
    let [a, b, c, d, ..] = by.elements();
    let total = a * a + b * b + c * c + d * d;
    let lean = a * a + b * b - c * c - d * d;
    let cross = a * c + b * d;
    let spread = (lean * lean + Real::from_int(4) * cross * cross).root();
    ((total + spread) * Real::HALF).root()
}
