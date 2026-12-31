//! 多角形と、直線とベジエの図形を塗る形。

use super::{WIDE, spot};
use crate::Point;
use sake_vector::real::Real;
use crate::paint::area::Reach;
use crate::paint::cover::Cover;
use crate::paint::shape::{Cut, Quadrant, Shape, Spot};
use sake_raster::gdi::bezier::flatten_quarter;

/// 点の種類の、下の 3 ビット (`PathPointTypePathTypeMask`)。
const KIND: u8 = 7;
/// 図形の始まりの点。
const START: u8 = 0;
/// ベジエの点。
const BEZIER: u8 = 3;
/// 図形を閉じる印 (`PathPointTypeCloseSubpath`)。
const CLOSE: u8 = 0x80;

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
    let contours = flattened(nodes)?.into_iter().map(|(contour, _)| contour).collect::<Vec<_>>();
    let shape = Shape::contours(&contours, smoothing);
    Some(Reach::Touches(Some(Cover::Shape(if alternate { shape.alternating() } else { shape }))))
}

/// 点の種類 `kind` がベジエの点か。
///
/// # 契約
/// - 後: 下の 3 ビットがベジエの種類か @proptest(sake_gdiplus_rules::stroke::tests::the_close_mark_keeps_the_kind)
#[must_use]
pub const fn is_bezier(kind: u8) -> bool {
    kind & KIND == BEZIER
}

/// 画素の座標の点と種類の並び `nodes` の図形の枠線の線分。図形ごとに、閉じる印のある図形は終わりから始めへも結ぶ。
/// ベジエは [`figures`] と同じ折れ線にする。
///
/// # 契約
/// - 拒む: [`figures`] の拒む点なら `None`
/// - 後: 線分の端は 1/16 画素の位置 @proptest(sake_gdiplus_rules::stroke::tests::a_closed_figure_traces_back_to_its_start)
#[must_use]
pub fn traced(nodes: &[(Point, u8)]) -> Option<Vec<[Point; 2]>> {
    if !near(nodes.iter().map(|(at, _)| at)) {
        return None;
    }
    let sixteenth = Real::from_bits(0x3d80_0000);
    let point = |(x, y): Spot| Point { x: Real::from_int(x) * sixteenth, y: Real::from_int(y) * sixteenth };
    let segments = flattened(nodes)?.into_iter().flat_map(|(contour, closed)| {
        let closing = contour.last().copied().zip(contour.first().copied()).filter(|_| closed);
        let open: Vec<[Spot; 2]> = contour.windows(2).filter_map(|pair| Some([*pair.first()?, *pair.get(1)?])).collect();
        open.into_iter().chain(closing.map(|(last, first)| [last, first]))
    });
    Some(segments.map(|ends| ends.map(point)).collect())
}

/// 線の向き。長い方の軸と、その符号。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Heading {
    Down,
    Up,
    Right,
    Left,
}

fn heading([from, to]: [Point; 2]) -> Heading {
    let (across, down) = (to.x - from.x, to.y - from.y);
    match (across.abs().below(down.abs()), Real::ZERO.below(down), across.below(Real::ZERO)) {
        (true, true, _) => Heading::Down,
        (true, false, _) => Heading::Up,
        (false, _, false) => Heading::Right,
        (false, _, true) => Heading::Left,
    }
}

/// 枠線の線分 `segments` を、直前の線の終わりにある長さの無い線を除き、除いた線の前後の端に [`Cut`] を付けて並べる。
/// 下向きの線の終わりは左下が欠け、次の線の同じ辺も欠ける。右向きの線の次が上向きの線なら、両方の右下が欠ける。
///
/// # 契約
/// - 後: 上の並び。始めの線は長さが無くても残る @proptest(sake_gdiplus_rules::stroke::tests::a_spent_segment_cuts_its_neighbours)
#[must_use]
pub fn spent(segments: Vec<[Point; 2]>) -> Vec<([Point; 2], Cut)> {
    let same = |a: Point, b: Point| a.x.equals(b.x) && a.y.equals(b.y);
    let mut kept: Vec<([Point; 2], Cut)> = Vec::new();
    // 直前の線の後に、長さの無い線があった
    let mut stalled = false;
    for [from, to] in segments {
        let mut head = None;
        if let Some((last, cut)) = kept.last_mut().filter(|(last, _)| same(last[1], from)) {
            if same(from, to) {
                if heading(*last) == Heading::Down {
                    cut.tail = Some(Quadrant::LowerLeft);
                }
                stalled = true;
                continue;
            }
            if stalled {
                if heading(*last) == Heading::Right && heading([from, to]) == Heading::Up {
                    cut.tail = Some(Quadrant::LowerRight);
                }
                head = cut.tail;
            }
        }
        stalled = false;
        kept.push(([from, to], Cut { head, tail: None }));
    }
    kept
}

fn near<'a>(mut points: impl Iterator<Item = &'a Point>) -> bool {
    points.all(|at| at.x.abs().at_most(WIDE) && at.y.abs().at_most(WIDE))
}

/// 図形ごとの 1/16 画素の点と、閉じる印があるか。
fn flattened(nodes: &[(Point, u8)]) -> Option<Vec<(Vec<Spot>, bool)>> {
    let narrow = |value: i64| {
        let [low, second, third, high, ..] = value.to_le_bytes();
        i32::from_le_bytes([low, second, third, high])
    };
    let wide = |(x, y): Spot| (i64::from(x), i64::from(y));
    let closes = |kind: u8| kind & CLOSE != 0;
    let mut contours: Vec<(Vec<Spot>, bool)> = Vec::new();
    let mut rest = nodes;
    while let Some((&(at, kind), after)) = rest.split_first() {
        let current = contours.last_mut().filter(|_| kind & KIND != START);
        match current {
            None => {
                contours.push((vec![spot(at)], closes(kind)));
                rest = after;
            }
            Some((contour, closed)) if kind & KIND == BEZIER => {
                let (&[(first, _), (second, _), (end, ending)], remaining) = rest.split_first_chunk::<3>()?;
                let start = *contour.last()?;
                let line = flatten_quarter([start, spot(first), spot(second), spot(end)].map(wide))?;
                contour.extend(line.into_iter().map(|(x, y)| (narrow(x), narrow(y))));
                *closed = closes(ending);
                rest = remaining;
            }
            Some((contour, closed)) => {
                contour.push(spot(at));
                *closed = closes(kind);
                rest = after;
            }
        }
    }
    Some(contours)
}
