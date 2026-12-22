//! 一本の線をペンでなぞった形。太さと色と縁の滑らかさで、一画素の歩み・菱形の跡・太さのある長方形に分かれる。

use crate::win::gdiplus::graphics::page::first_pixel;
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::paint::area::{ROUGH, Reach, sighted, too_large};
use crate::win::gdiplus::paint::cover::Cover;
use crate::win::gdiplus::paint::shape::{Shape, Spot};
use crate::win::gdiplus::paint::trace::trace;
use crate::win::gdiplus::pen::Pen;
use crate::win::gdiplus::real::Real;

/// 画素の中の位置の細かさ (16)。
const FINE: Real = Real::from_bits(0x4180_0000);
/// 一画素の太さで描く太さの最大 (1.5)。
const THIN: Real = Real::from_bits(0x3fc0_0000);
/// 線の届く所を広げる、World の単位の太さの最小 (1 より少しだけ大きい)。
const LEAST: Real = Real::from_bits(0x3f80_0008);
/// 0 とみなす長さの最大。
const NEAR: Real = Real::from_bits(0x3a1c_4000);
/// 長さが 0 か 0 でないかの境 (2^-23)。
const FLAT: Real = Real::from_bits(0x3400_0000);

/// 点 `point` の、装置の 1/16 画素の位置。
///
/// # 契約
/// - 後: 1/256 画素の一番近い位置から切り上げる @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn(Point) -> Spot)]
fn spot(point: Point) -> Spot {
    (first_pixel(point.x * FINE), first_pixel(point.y * FINE))
}

/// `a` から `b` までの、小さい方と長さ。
///
/// # 契約
/// - 後: 長さが [`NEAR`] より大きくなければ 0 とする。NaN も 0 @test(sake::guests gdipdraw::the_default_host_matches_windows)
fn extent(a: Real, b: Real) -> (Real, Real) {
    let least = a.smaller(b);
    let length = a.larger(b) - least;
    (least, if NEAR.below(length) { length } else { Real::ZERO })
}

/// 線 `ends` を太さ `width` で太らせた、四つの角。長さ 1 が `dots` 画素で、`ends` は装置の画素。
///
/// # 契約
/// - 拒む: `dots` 倍の行列を裏返せなければ `None`
/// - 後: 装置の画素の位置。線を一度元の長さへ戻し、線に垂直な向きへ半分ずつ動かしてから、装置へ直す @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn([Point; 2], Real, Real) -> Option<[Point; 4]>)]
fn outline(ends: [Point; 2], width: Real, dots: Real) -> Option<[Point; 4]> {
    let device = Matrix::of([dots, Real::ZERO, Real::ZERO, dots, Real::ZERO, Real::ZERO]);
    let world = device.inverted()?;
    let [from, to] = ends.map(|end| world.point(end));
    let (across, down) = (to.x - from.x, to.y - from.y);
    let length = (down * down + across * across).root();
    let (x, y) = (across / length, down / length);
    let left = width * Real::HALF;
    let right = left - width;
    let moved = |end: Point, by: Real| device.point(Point { x: by * y + end.x, y: by * -x + end.y });
    Some([moved(from, left), moved(to, left), moved(to, right), moved(from, right)])
}

/// ペン `pen` で線 `ends` を、長さ 1 が `dots` 画素の、大きさ `size` の絵に、縁の滑らかさ `smoothing` で引くと届く所。
///
/// # 契約
/// - 前: 絵の幅と高さは 2^31 より小さい (絵を作る関数が負の大きさを拒む) @caller
/// - 後: 両端が近すぎて線の無いときと、太さ 0 の縦か横の線は `Outside`。線を囲む長方形を太さの分だけ広げ、四つの値のどれかが受け取る大きさを超えれば `TooLarge`、絵の外なら `Outside`。World と画素の他の単位で 1.5 画素より太い線は、塗る画素の無い `Touches` @test(sake::guests gdipdraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はゲストの値でどの値でも
#[flux_rs::spec(fn([Point; 2], &Pen, (Real, u32), (u32, u32)) -> Reach)]
pub(super) fn stroke(ends: [Point; 2], pen: &Pen, (dots, smoothing): (Real, u32), size: (u32, u32)) -> Reach {
    let [from, to] = ends.map(|end| Point { x: end.x * dots, y: end.y * dots });
    let ((left, width), (top, height)) = (extent(from.x, to.x), extent(from.y, to.y));
    let thickness = pen.dots(dots);
    let spread = if pen.scales() { LEAST.larger(thickness) } else { thickness };
    let grown = |least: Real, length: Real| (least - spread, length + (spread + spread));
    let empty = !FLAT.below(width) && !FLAT.below(height);
    let ((left, width), (top, height)) = if empty { ((left, width), (top, height)) } else { (grown(left, width), grown(top, height)) };
    if width.abs().below(FLAT) || height.abs().below(FLAT) {
        return Reach::Outside;
    }
    let bounds = [left, top, width, height];
    if bounds.into_iter().any(too_large) {
        return Reach::TooLarge;
    }
    if !sighted(bounds, size) {
        return Reach::Outside;
    }
    let rough = smoothing == ROUGH;
    Reach::Touches(if thickness.at_most(THIN) {
        let (from, to) = (spot(from), spot(to));
        if rough && pen.is_opaque() { trace(from, to, size).map(Cover::Trace) } else { Some(Cover::Shape(Shape::swept(from, to, smoothing))) }
    } else {
        let width = if pen.scales() { pen.width() } else { thickness / dots };
        let corners = pen.widens().then(|| outline([from, to], width, dots)).flatten();
        corners.map(|corners| Cover::Shape(Shape::of(&corners.map(spot), smoothing)))
    })
}
