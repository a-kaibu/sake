//! 道と、線の跡と、線の端。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use proptest::prelude::*;
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::cap::fits;
use sake_gdiplus_rules::paint::area::density;
use sake_gdiplus_rules::paint::shape::Shape;
use sake_gdiplus_rules::path::{Node, Path};
use sake_gdiplus_rules::status::Status;

use super::{real, small};

/// 点 `points` を直線で結んだ道。
fn open(points: &[(i32, i32)]) -> Path {
    Path { fill: 0, nodes: points.iter().map(|&(x, y)| Node { at: Point { x: real(x), y: real(y) }, kind: 1 }).collect(), fresh: false }
}

proptest! {
    #[test]
    fn a_rectangle_adds_its_four_corners(at in (small(), small()), size in (-8_i32..64, -8_i32..64), before in prop::collection::vec((small(), small()), 0..4)) {
        let mut path = open(&before);
        let [x, y, width, height] = [at.0, at.1, size.0, size.1];
        prop_assert_eq!(path.add_rectangle([x, y, width, height].map(real), Arithmetic::Nearest), Status::Ok);
        let (right, bottom) = (x.saturating_add(width), y.saturating_add(height));
        let mut wanted = before.clone();
        if width > 0 && height > 0 {
            wanted.extend([(x, y), (right, y), (right, bottom), (x, bottom)]);
            prop_assert!(path.is_closed());
        }
        prop_assert_eq!(path.points(), open(&wanted).points());
    }

    #[test]
    fn an_ellipse_stays_in_its_rectangle_and_touches_each_side(at in (small(), small()), half in (0_i32..32, 0_i32..32)) {
        let mut path = Path::new(0);
        let (width, height) = (half.0.saturating_mul(2), half.1.saturating_mul(2));
        let [x, y, across, down] = [at.0, at.1, width, height].map(real);
        prop_assert_eq!(path.add_ellipse([x, y, across, down]), Status::Ok);
        let points = path.points();
        prop_assert!(points.len() == 13 && points.first() == points.last() && path.is_closed());
        prop_assert!(points.iter().all(|point| x.at_most(point.x) && point.x.at_most(x + across) && y.at_most(point.y) && point.y.at_most(y + down)));
        prop_assert!([x, x + across].iter().all(|side| points.iter().any(|point| point.x.equals(*side))));
        prop_assert!([y, y + down].iter().all(|side| points.iter().any(|point| point.y.equals(*side))));
    }

    #[test]
    fn a_swept_line_reaches_the_rows_of_its_ends(from in (0_i32..64, 0_i32..64), to in (0_i32..64, 0_i32..64), smoothing in 0_u32..7) {
        let place = |(x, y): (i32, i32)| (x.saturating_mul(16), y.saturating_mul(16));
        let shape = Shape::swept(place(from), place(to), smoothing);
        let (across, down) = density(smoothing);
        prop_assert_eq!(shape.full(), across.saturating_mul(down).unsigned_abs());
        let lines = shape.lines(64);
        for (_, y) in [from, to] {
            prop_assert!(lines.contains(&y.unsigned_abs()), "{:?} {}", lines, y);
        }
    }

    #[test]
    fn a_cap_needs_a_body_under_the_line(deep in 1_i32..64, wide in 1_i32..64, fill in prop::collection::vec((small(), small()), 1..3), line in prop::collection::vec((small(), small()), 0..4)) {
        let none = Path::new(0);
        let stroke = open(&line);
        let whole = if line.len() == 1 { Err(Status::InvalidParameter) } else { Ok(()) };
        prop_assert_eq!(fits(&none, &stroke, Arithmetic::Nearest), whole);
        prop_assert_eq!(fits(&open(&fill), &stroke, Arithmetic::Nearest), Err(Status::InvalidParameter));
        let left = wide.wrapping_neg();
        let below = open(&[(left, deep.wrapping_neg()), (wide, deep.wrapping_neg()), (0, deep)]);
        prop_assert_eq!(fits(&below, &stroke, Arithmetic::Nearest), whole);
        let above = open(&[(left, deep), (wide, deep), (0, deep.saturating_mul(2))]);
        prop_assert_eq!(fits(&above, &stroke, Arithmetic::Nearest), Err(Status::NotImplemented));
    }
}
