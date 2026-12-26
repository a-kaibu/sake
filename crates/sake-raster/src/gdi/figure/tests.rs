use crate::geom::{Point, Size};
use crate::gdi::figure::Sweep;
use proptest::prelude::*;

use crate::gdi::arc::{Reach, Turn};
use super::super::region::Area;
use crate::gdi::plane::{Frame, Plane};
use super::{Figure, Segment, whole};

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
