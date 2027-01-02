use proptest::prelude::*;
use sake_raster::gdi::plane::{Corners, Plane};
use sake_raster::geom::Point;

use super::{ceiled, covered, line_end};

proptest! {
    #[test]
    fn the_box_holds_the_pixels_of_the_ceiled_corners(
        (x0, y0, x1, y1) in (-2000..2000_i32, -2000..2000_i32, -2000..2000_i32, -2000..2000_i32),
        (dx, dy) in (-100..100_i64, -100..100_i64),
        sixteenths in -100_000..100_000_i64,
    ) {
        // 切り上げは、16 倍して元の値を下回らない最も小さい画素。
        let pixel = ceiled(sixteenths);
        prop_assert!(pixel.saturating_mul(16) >= sixteenths && pixel.saturating_sub(1).saturating_mul(16) < sixteenths);
        let area = covered(&Plane::Shift(Point { x: dx, y: dy }), Corners(Point { x: x0, y: y0 }, Point { x: x1, y: y1 }));
        let columns = [i64::from(x0).saturating_add(dx), i64::from(x1).saturating_add(dx)];
        let rows = [i64::from(y0).saturating_add(dy), i64::from(y1).saturating_add(dy)];
        prop_assert_eq!((area.left, area.right), (columns.into_iter().min().unwrap_or(0), columns.into_iter().max().unwrap_or(0).saturating_add(1)));
        prop_assert_eq!((area.top, area.bottom), (rows.into_iter().min().unwrap_or(0), rows.into_iter().max().unwrap_or(0).saturating_add(1)));
    }

    #[test]
    fn a_translated_line_starts_on_whole_pixels((x, y) in (-100_000..100_000_i64, -100_000..100_000_i64)) {
        let floored = |value: i64| value.div_euclid(16).saturating_mul(16);
        prop_assert_eq!(line_end(true, (x, y)), (floored(x), floored(y)));
        prop_assert_eq!(line_end(false, (x, y)), (x, y));
    }
}
