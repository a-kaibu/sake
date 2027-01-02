//! 行の位置を、画素を一つずつ数える別の道と比べる。

use proptest::prelude::*;

use super::rows_of;
use crate::geom::{Point, Size};
use crate::surface::plane::{Format, Plane, Rect};

proptest! {
    #[test]
    fn rows_start_at_the_left_pixel_of_each_row((width, height, left, top, right, bottom) in (1u32..24, 1u32..12, 0i32..24, 0i32..12, 0i32..26, 0i32..14)) {
        let plane = Plane::surface(Size { width, height }, Format::Rgb32).unwrap();
        let rect = Rect { left, top, right, bottom };
        let found = rows_of(plane, rect).map(|rows| (rows.ys.clone().map(|y| rows.start(y)).collect::<Vec<_>>(), rows.length));
        let inside = left < right && top < bottom && right <= i32::try_from(width).unwrap() && bottom <= i32::try_from(height).unwrap();
        let expected = inside.then(|| {
            let starts = (top..bottom).map(|y| plane.offset(Point { x: left.unsigned_abs(), y: y.unsigned_abs() }).map(|at| usize::try_from(at).unwrap())).collect();
            (starts, usize::try_from(right.abs_diff(left)).unwrap().saturating_mul(4))
        });
        prop_assert_eq!(found, expected);
    }
}
