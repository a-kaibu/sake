use crate::geom::{Point, Size};
use crate::gdi::figure::Sweep;
use proptest::prelude::*;

use crate::gdi::arc::{Reach, Turn};
use super::super::region::Area;
use crate::gdi::plane::{Frame, Plane};
use super::{Between, Figure, Segment, Slice, whole};

proptest! {
    #[test]
    fn flattening_leaves_lines_alone(points in prop::collection::vec((-500_i64..500, -500_i64..500), 1..9), closed: bool) {
        let spots: Vec<(i64, i64)> = points.into_iter().map(|(x, y)| whole(Point { x, y })).collect();
        let figure = Figure::polyline(&spots, closed).unwrap();
        prop_assert_eq!(&figure.flattened(), &figure);
        let mut outline = spots.clone();
        outline.extend(closed.then_some(spots[0]));
        prop_assert_eq!(figure.outline(), outline);
    }

    #[test]
    fn a_shape_turned_round_covers_the_same_box(left in -90_i64..90, top in -90_i64..90, width in 2_i64..80, height in 2_i64..80, corner in (1_i32..40, 1_i32..40)) {
        let area = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let bounds = |figure: &Figure| {
            let outline = figure.outline();
            let (x, y) = (outline.iter().map(|at| at.0), outline.iter().map(|at| at.1));
            (x.clone().min(), y.clone().min(), x.max(), y.max())
        };
        let frame = (Some(left.saturating_mul(16)), Some(top.saturating_mul(16)), Some(area.right.saturating_sub(1).saturating_mul(16)), Some(area.bottom.saturating_sub(1).saturating_mul(16)));
        for turn in [Turn::Counterclockwise, Turn::Clockwise] {
            let boxed = Frame::of_pixels(area, Reach::Framed, turn).unwrap();
            for figure in [Figure::rectangle(&boxed), Figure::ellipse(&boxed).unwrap(), Figure::round_rect(&boxed, Size { width: corner.0, height: corner.1 }).unwrap()] {
                prop_assert!(figure.closed);
                prop_assert_eq!(bounds(&figure), frame);
            }
        }
    }

    /// 弧の輪郭は、どの点も箱の楕円の上 (二画素の内) にあり、始めと終わりは中心から見た二つの点の向き。弦は閉じ、扇は中心で終わる。
    #[test]
    fn arcs_stay_on_the_ellipse(size in (40_i64..200, 40_i64..200), from in 0.0..core::f64::consts::TAU, to in 0.0..core::f64::consts::TAU, clockwise: bool) {
        let area = Area { left: 0, top: 0, right: size.0, bottom: size.1 };
        let turn = if clockwise { Turn::Clockwise } else { Turn::Counterclockwise };
        let frame = Frame::of_pixels(area, Reach::Framed, turn).unwrap();
        let real = |value: i64| f64::from(i32::try_from(value).unwrap());
        // 中心と半径 (画素)。
        let [across, down] = [size.0, size.1].map(|length| real(length.saturating_sub(1)) / 2.0);
        let aim = |angle: f64| Point { x: crate::single::floor_i32(across + 5000.0 * libm::cos(angle)), y: crate::single::floor_i32(down - 5000.0 * libm::sin(angle)) };
        let between = Between { start: aim(from), end: aim(to) };
        // 楕円を単位円に写した点。
        let round = |at: (i64, i64)| ((real(at.0) / 16.0 - across) / across, (down - real(at.1) / 16.0) / down);
        let near = |at: (i64, i64), angle: f64| {
            let (x, y) = ((real(at.0) / 16.0 - across), (down - real(at.1) / 16.0));
            let far = libm::hypot(x, y);
            libm::hypot(x - far * libm::cos(angle), y - far * libm::sin(angle)) <= 3.0
        };
        let arc = Figure::arc(&frame, between, Slice::Arc).unwrap();
        let spots = arc.corners();
        prop_assert!(!arc.closed);
        for at in &spots {
            let (x, y) = round(*at);
            prop_assert!((libm::hypot(x, y) - 1.0).abs() * across.min(down) <= 2.0, "{:?}", at);
        }
        prop_assert!(near(spots[0], from) && near(*spots.last().unwrap(), to), "{:?}", spots);
        let chord = Figure::arc(&frame, between, Slice::Chord).unwrap();
        prop_assert!(chord.closed && chord.segments == arc.segments && chord.start == arc.start);
        let pie = Figure::arc(&frame, between, Slice::Pie).unwrap();
        let (x, y) = round(pie.end());
        prop_assert!(pie.closed && libm::hypot(x * across, y * down) <= 1.0);
        prop_assert_eq!(&pie.segments[..arc.segments.len()], &arc.segments[..]);
    }

    /// AngleArc の弧は、中心からの距離が半径で、始めの角度から、反時計回りに角度の分だけ進んだ所で終わる。
    #[test]
    fn angle_arcs_keep_the_radius(center in (-300_i32..300, -300_i32..300), radius in 8_i64..300, start in -360.0_f32..360.0, by in -350.0_f32..350.0) {
        let figure = Figure::angle_arc(&Plane::Shift(Point::default()), Point { x: center.0, y: center.1 }, radius, Sweep { start, by }).unwrap();
        prop_assert!(!figure.closed);
        let real = |value: i64| f64::from(i32::try_from(value).unwrap()) / 16.0;
        let off = |at: (i64, i64)| (real(at.0) - f64::from(center.0), f64::from(center.1) - real(at.1));
        let reach = f64::from(i32::try_from(radius).unwrap());
        for at in figure.corners() {
            let (x, y) = off(at);
            prop_assert!((libm::hypot(x, y) - reach).abs() <= 1.5, "{:?}", at);
        }
        for (at, degrees) in [(figure.start, f64::from(start)), (figure.end(), f64::from(start) + f64::from(by))] {
            let ((x, y), angle) = (off(at), degrees.to_radians());
            prop_assert!(libm::hypot(x - reach * libm::cos(angle), y - reach * libm::sin(angle)) <= 1.5, "{:?}", at);
        }
    }
}

#[test]
fn an_empty_box_has_no_figure() {
    let area = Area { left: 3, top: 4, right: 3, bottom: 9 };
    assert_eq!(Frame::of_pixels(area, Reach::Framed, Turn::Counterclockwise), None);
    assert_eq!(Segment::Line((1, 2)).end(), (1, 2));
}

#[test]
fn angle_arcs_match_the_measured_paths() {
    let arc = |x, y, radius, start, sweep| {
        let figure = Figure::angle_arc(&Plane::Shift(Point::default()), Point { x, y }, radius, Sweep { start, by: sweep }).unwrap();
        let mut points = vec![figure.start];
        for segment in &figure.segments {
            match *segment {
                Segment::Curve(spots) => points.extend(spots),
                Segment::Line(end) => panic!("弧の中の直線 {end:?}"),
            }
        }
        points
    };
    assert_eq!(arc(50, 50, 40, 30.0, 100.0), [(1354, 480), (1240, 282), (1029, 160), (800, 160), (649, 160), (504, 213), (389, 310)]);
    assert_eq!(arc(50, 50, 40, 30.0, -100.0), [(1354, 480), (1410, 577), (1440, 687), (1440, 800), (1440, 1069), (1272, 1309), (1019, 1401)]);
    assert_eq!(arc(0, 0, 10, 0.0, 45.0), [(160, 0), (160, -42), (143, -83), (113, -113)]);
    // 32 ビットで折り返す箱 (guest/anglearc.golden の below)。
    let (low, high) = (i64::from(i32::MIN), i64::from(i32::MAX));
    let up = low.saturating_add(16);
    let right = high.saturating_sub(15);
    assert_eq!(arc(0, 0, (1 << 27) - 1, 0.0, 90.0), [(right, low), (right, low.saturating_add(9)), (right.saturating_add(7), up), (low, up), (low, up), (low, up), (low, up)]);
    assert_eq!(Figure::angle_arc(&Plane::Shift(Point::default()), Point::default(), 1 << 31, Sweep { start: 0.0, by: 45.0 }), None);
}

proptest::proptest! {
    #[test]
    fn a_displaced_figure_moves_every_point((x, y) in (-1000i64..1000, -1000i64..1000), (across, down) in (-1000i32..1000, -1000i32..1000), closed in proptest::bool::ANY) {
        let figure = Figure { start: (x, y), segments: vec![Segment::Line((y, x)), Segment::Curve([(x, x), (y, y), (x, y)])], closed };
        let by = Point { x: across, y: down };
        let moved = figure.displaced(by);
        let (dx, dy): (i64, i64) = (i64::from(across).wrapping_mul(16), i64::from(down).wrapping_mul(16));
        let shifted = |x: i64, y: i64| (x.wrapping_add(dx), y.wrapping_add(dy));
        proptest::prop_assert_eq!(moved.start, (x.wrapping_add(dx), y.wrapping_add(dy)));
        proptest::prop_assert_eq!(moved.closed, closed);
        proptest::prop_assert_eq!(moved.segments, vec![Segment::Line(shifted(y, x)), Segment::Curve([shifted(x, x), shifted(y, y), shifted(x, y)])]);
    }
}
