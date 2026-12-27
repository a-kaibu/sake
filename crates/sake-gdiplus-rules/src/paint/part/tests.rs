use proptest::prelude::*;
use sake_geom::{Point, Size};

use super::{Part, surrounded};
use crate::paint::turned::Source;
use crate::paint::wrap::Wrap;

fn parts() -> impl Strategy<Value = Part> {
    (0_i32..100, 0_i32..100, 1_u32..50, 1_u32..3).prop_map(|(x, y, height, radius)| Part { origin: Point { x, y }, height, radius })
}

fn wraps() -> impl Strategy<Value = Option<Wrap>> {
    proptest::option::of((0_u32..4, any::<u32>()).prop_map(|(mode, color)| Wrap { mode, color }))
}

proptest! {
    #[test]
    fn a_range_with_a_margin_is_surrounded(x in 0_u32..9, y in 0_u32..9, width in 1_u32..9, height in 1_u32..9, after in 0_u32..9, radius in 0_u32..3) {
        let picture = Size { width: x.wrapping_add(width).wrapping_add(after), height: y.wrapping_add(height).wrapping_add(after) };
        let origin = Point { x: x.cast_signed(), y: y.cast_signed() };
        let room = x >= radius && y >= radius && after >= radius;
        prop_assert_eq!(surrounded(origin, Size { width, height }, (picture, radius)), room);
    }

    #[test]
    fn inside_is_the_picture_itself(part in parts(), at in 0_u32..50, wrap in wraps()) {
        prop_assert_eq!(part.column(i64::from(at)), i64::from(at).wrapping_add(i64::from(part.origin.x)));
        let moved = part.moved(Source { column: i64::from(at), row: i64::from(at) });
        prop_assert_eq!(moved.row, i64::from(at).wrapping_add(i64::from(part.origin.y)));
        if at < part.height {
            prop_assert_eq!(part.row(i64::from(at), wrap), Some(i64::from(at).wrapping_add(i64::from(part.origin.y))));
        }
    }

    #[test]
    fn rows_stay_in_the_band(part in parts(), at in -200_i64..200, wrap in wraps()) {
        if let Some(row) = part.row(at, wrap) {
            let top = i64::from(part.origin.y).wrapping_sub(i64::from(part.radius));
            let bottom = i64::from(part.origin.y).wrapping_add(i64::from(part.height)).wrapping_add(i64::from(part.radius));
            prop_assert!(top <= row && row < bottom);
        }
    }
}
