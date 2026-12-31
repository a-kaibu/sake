//! 多角形と、直線とベジエの図形を塗る形。

use super::{WIDE, spot};
use crate::Point;
use crate::paint::area::Reach;
use crate::paint::cover::Cover;
use crate::paint::shape::{Shape, Spot};
use sake_raster::gdi::bezier::flatten_quarter;

/// 点の種類の、下の 3 ビット (`PathPointTypePathTypeMask`)。
const KIND: u8 = 7;
/// 図形の始まりの点。
const START: u8 = 0;
/// ベジエの点。
const BEZIER: u8 = 3;

/// 画素の座標の角 `corners` を順に結んで閉じた多角形を、塗り方 `alternate` (真なら交わりの偶奇) と縁の滑らかさ
/// `smoothing` で塗ると届く所。角が有限でないか大きすぎれば `None`。
///
/// # 契約
/// - 拒む: 角のどれかが NaN か大きさが [`WIDE`] を超えれば `None`
/// - 後: 角が 3 つより少なければ `Outside`、他は角を結んだ形 @proptest(sake_gdiplus_rules::stroke::tests::a_polygon_of_fewer_than_three_corners_paints_nothing)
#[must_use]
pub fn polygon(corners: &[Point], alternate: bool, smoothing: u32) -> Option<Reach> {
    if !near(corners.iter()) {
        return None;
    }
    if corners.len() < 3 {
        return Some(Reach::Outside);
    }
    let spots: Vec<Spot> = corners.iter().copied().map(spot).collect();
    let shape = Shape::of(&spots, smoothing);
    Some(Reach::Touches(Some(Cover::Shape(if alternate { shape.alternating() } else { shape }))))
}

/// 画素の座標の点と種類の並び `nodes` の図形を閉じて、塗り方 `alternate` と縁の滑らかさ `smoothing` で塗ると届く所。
/// ベジエは GDI+ の細かさの折れ線にする。点が有限でないか大きすぎれば `None`。
///
/// # 契約
/// - 拒む: 点のどれかが NaN か大きさが [`WIDE`] を超えるか、一つのベジエの点が 1024 画素より離れるか、ベジエの点が
///   三つそろわなければ `None`
/// - 後: 1/16 画素の位置の図形を合わせた形 @proptest(sake_gdiplus_rules::stroke::tests::a_curve_far_from_the_picture_is_refused)
#[must_use]
pub fn figures(nodes: &[(Point, u8)], alternate: bool, smoothing: u32) -> Option<Reach> {
    if !near(nodes.iter().map(|(at, _)| at)) {
        return None;
    }
    let contours = flattened(nodes)?;
    let shape = Shape::contours(&contours, smoothing);
    Some(Reach::Touches(Some(Cover::Shape(if alternate { shape.alternating() } else { shape }))))
}

fn near<'a>(mut points: impl Iterator<Item = &'a Point>) -> bool {
    points.all(|at| at.x.abs().at_most(WIDE) && at.y.abs().at_most(WIDE))
}

fn flattened(nodes: &[(Point, u8)]) -> Option<Vec<Vec<Spot>>> {
    let narrow = |value: i64| {
        let [low, second, third, high, ..] = value.to_le_bytes();
        i32::from_le_bytes([low, second, third, high])
    };
    let wide = |(x, y): Spot| (i64::from(x), i64::from(y));
    let mut contours: Vec<Vec<Spot>> = Vec::new();
    let mut rest = nodes;
    while let Some((&(at, kind), after)) = rest.split_first() {
        let current = contours.last_mut().filter(|_| kind & KIND != START);
        match current {
            None => {
                contours.push(vec![spot(at)]);
                rest = after;
            }
            Some(contour) if kind & KIND == BEZIER => {
                let (&[(first, _), (second, _), (end, _)], remaining) = rest.split_first_chunk::<3>()?;
                let start = *contour.last()?;
                let line = flatten_quarter([start, spot(first), spot(second), spot(end)].map(wide))?;
                contour.extend(line.into_iter().map(|(x, y)| (narrow(x), narrow(y))));
                rest = remaining;
            }
            Some(contour) => {
                contour.push(spot(at));
                rest = after;
            }
        }
    }
    Some(contours)
}
