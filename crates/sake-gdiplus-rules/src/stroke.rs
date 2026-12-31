//! 一本の線をペンでなぞった形。太さと色と縁の滑らかさで、一画素の歩み・菱形の跡・太さのある長方形に分かれる。

use crate::clip::Block;
use crate::grid::first_pixel;
use crate::matrix::Matrix;
use crate::Point;
use crate::paint::area::{ROUGH, Reach, sighted, too_large};
use crate::paint::cover::Cover;
use crate::paint::shape::{Shape, Spot};
use crate::paint::trace::trace;
use sake_geom::Size;
use sake_raster::gdi::bezier::flatten_quarter;
use sake_vector::real::Real;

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

/// ペンの、線の形を決める値。
#[derive(Clone, Copy, Debug)]
pub struct Nib {
    /// 装置の画素で数えた太さ。
    pub thickness: Real,
    /// 線に使う太さ (ペンの単位のまま)。
    pub width: Real,
    /// 太さが描く先の長さの単位に従うか。
    pub scales: bool,
    /// 色が不透明か。
    pub opaque: bool,
    /// 1.5 画素より太い線を描けるか。
    pub widens: bool,
}

impl Nib {
    /// ワールドの単位の太さなら、拡大率 `scale` を掛けたペン。他の単位の太さは拡大を受けない。
    ///
    /// # 契約
    /// - 後: 上のペン @test(sake::guests gdipline::the_default_host_matches_windows)
    #[must_use]
    pub fn magnified(self, scale: Real) -> Nib {
        if self.scales { Nib { thickness: self.thickness * scale, width: self.width * scale, ..self } } else { self }
    }
}

/// 点 `point` の、装置の 1/16 画素の位置。
///
/// # 契約
/// - 後: 1/256 画素の一番近い位置から切り上げる @test(sake::guests gdipdraw::the_default_host_matches_windows)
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

/// 線の両端を画素の座標にした点と、両端を囲む長方形の (左, 幅) と (上, 高さ)。
fn device_line(ends: [Point; 2], dots: Real) -> ([Point; 2], (Real, Real), (Real, Real)) {
    let [from, to] = ends.map(|end| Point { x: end.x * dots, y: end.y * dots });
    ([from, to], extent(from.x, to.x), extent(from.y, to.y))
}

/// 整数の端 `ends` を、拡大 `scale` と移動 `shift` で移したもの。
#[must_use]
pub fn moved_ends(ends: [(i32, i32); 2], (scale, shift): (Real, Point)) -> [Point; 2] {
    ends.map(|(x, y)| Point { x: Real::from_int(x) * scale + shift.x, y: Real::from_int(y) * scale + shift.y })
}

/// ペン `nib` で線 `ends` を引いた画素を全て含む画素の長方形。両端を囲む長方形を、太さ (一画素より細ければ一画素) だけ
/// 広げる。
///
/// # 契約
/// - 後: 上の長方形 @proptest(sake_gdiplus_rules::stroke::tests::the_reached_block_holds_both_ends)
#[must_use]
pub fn reached(ends: [Point; 2], nib: Nib, dots: Real) -> Block {
    let (_, (left, width), (top, height)) = device_line(ends, dots);
    let margin = nib.thickness.larger(Real::from_int(1));
    Block::covering([left - margin, top - margin, left + width + margin, top + height + margin])
}

/// ペン `nib` で線 `ends` を、長さ 1 が `dots` 画素の、大きさ `size` の絵に、縁の滑らかさ `smoothing` で引くと届く所。
///
/// # 契約
/// - 前: 絵の幅と高さは 2^31 より小さい (絵を作る関数が負の大きさを拒む) @caller
/// - 後: 両端が近すぎて線の無いときと、太さ 0 の縦か横の線は `Outside`。線を囲む長方形を太さの分だけ広げ、四つの値のどれかが受け取る大きさを超えれば `TooLarge`、絵の外なら `Outside`。World と画素の他の単位で 1.5 画素より太い線は、塗る画素の無い `Touches` @test(sake::guests gdipdraw::the_default_host_matches_windows)
#[must_use]
pub fn stroke(ends: [Point; 2], nib: Nib, (dots, smoothing): (Real, u32), size: Size<u32>) -> Reach {
    let ([from, to], (left, width), (top, height)) = device_line(ends, dots);
    let thickness = nib.thickness;
    let spread = if nib.scales { LEAST.larger(thickness) } else { thickness };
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
        if rough && nib.opaque { trace(from, to, size).map(Cover::Trace) } else { Some(Cover::Shape(Shape::swept(from, to, smoothing))) }
    } else {
        let width = if nib.scales { nib.width } else { thickness / dots };
        let corners = nib.widens.then(|| outline([from, to], width, dots)).flatten();
        corners.map(|corners| Cover::Shape(Shape::of(&corners.map(spot), smoothing)))
    })
}

/// 回転や傾きのある変換で移した長方形を塗る時の、角の座標の大きさの限り (2^24)。
const WIDE: Real = Real::from_bits(0x4b80_0000);

/// 回転や傾きのある変換で移した幅 `size.0`、高さ `size.1` の長方形 (角は画素の座標で左上から右回り) を、縁の
/// 滑らかさ `smoothing` で塗ると届く所。角が有限でないか大きすぎれば `None`。
///
/// # 契約
/// - 拒む: 角のどれかが NaN か大きさが [`WIDE`] を超えれば `None`
/// - 後: 幅か高さが正でなければ `Outside`、他は角を結んだ形 @test(sake::guests gdipturn::the_default_host_matches_windows)
#[must_use]
pub fn turned(corners: [Point; 4], (width, height): (Real, Real), smoothing: u32) -> Option<Reach> {
    if !(Real::ZERO.below(width) && Real::ZERO.below(height)) {
        return Some(Reach::Outside);
    }
    let near = corners.iter().all(|corner| corner.x.abs().at_most(WIDE) && corner.y.abs().at_most(WIDE));
    near.then(|| Reach::Touches(Some(Cover::Shape(Shape::of(&corners.map(spot), smoothing)))))
}

mod under;
pub use under::{stretches, under};

/// 画素の座標の角 `corners` を順に結んで閉じた多角形を、塗り方 `alternate` (真なら交わりの偶奇) と縁の滑らかさ
/// `smoothing` で塗ると届く所。角が有限でないか大きすぎれば `None`。
///
/// # 契約
/// - 拒む: 角のどれかが NaN か大きさが [`WIDE`] を超えれば `None`
/// - 後: 角が 3 つより少なければ `Outside`、他は角を結んだ形 @proptest(sake_gdiplus_rules::stroke::tests::a_polygon_of_fewer_than_three_corners_paints_nothing)
#[must_use]
pub fn polygon(corners: &[Point], alternate: bool, smoothing: u32) -> Option<Reach> {
    let near = corners.iter().all(|corner| corner.x.abs().at_most(WIDE) && corner.y.abs().at_most(WIDE));
    if !near {
        return None;
    }
    if corners.len() < 3 {
        return Some(Reach::Outside);
    }
    let spots: Vec<Spot> = corners.iter().copied().map(spot).collect();
    let shape = Shape::of(&spots, smoothing);
    Some(Reach::Touches(Some(Cover::Shape(if alternate { shape.alternating() } else { shape }))))
}

/// 画素の座標の点 `controls` (始点の後に、制御点 2 つと終点の組が続く) のベジエで囲んだ形を、縁の滑らかさ
/// `smoothing` で塗ると届く所。点が有限でないか大きすぎれば `None`。
///
/// # 契約
/// - 拒む: 点のどれかが NaN か大きさが [`WIDE`] を超えるか、一つのベジエの点が 1024 画素より離れれば `None`
/// - 後: 1/16 画素の位置の、1/4 画素の平坦化の折れ線を結んだ形 @proptest(sake_gdiplus_rules::stroke::tests::a_curve_far_from_the_picture_is_refused)
#[must_use]
pub fn curved(controls: &[Point], smoothing: u32) -> Option<Reach> {
    if !controls.iter().all(|at| at.x.abs().at_most(WIDE) && at.y.abs().at_most(WIDE)) {
        return None;
    }
    let placed: Vec<(i64, i64)> = controls.iter().map(|at| spot(*at)).map(|(x, y)| (i64::from(x), i64::from(y))).collect();
    let mut flat: Vec<(i64, i64)> = Vec::new();
    for (&start, piece) in placed.iter().step_by(3).zip(placed.get(1..)?.chunks_exact(3)) {
        let &[first, second, end] = piece else { return None };
        if flat.is_empty() {
            flat.push(start);
        }
        flat.extend(flatten_quarter([start, first, second, end])?);
    }
    let narrow = |value: i64| {
        let [low, second, third, high, ..] = value.to_le_bytes();
        i32::from_le_bytes([low, second, third, high])
    };
    let flat: Vec<Spot> = flat.into_iter().map(|(x, y)| (narrow(x), narrow(y))).collect();
    Some(Reach::Touches(Some(Cover::Shape(Shape::of(&flat, smoothing).alternating()))))
}

#[cfg(test)]
mod tests;
