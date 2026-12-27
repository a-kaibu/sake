use proptest::prelude::*;
use sake_geom::{Point, Size};

use super::{Cut, Part};
use crate::paint::stretch::Kernel;
use crate::paint::wrap::Wrap;

fn parts() -> impl Strategy<Value = Part> {
    (0_i32..100, 0_i32..100, 1_u32..50, 1_u32..3, 0_u32..4).prop_map(|(x, y, height, radius, after)| Part { origin: Point { x, y }, height, radius, limit: y.cast_unsigned().wrapping_add(height).wrapping_add(after) })
}

fn wraps() -> impl Strategy<Value = Option<Wrap>> {
    proptest::option::of((0_u32..4, any::<u32>()).prop_map(|(mode, color)| Wrap { mode, color }))
}

fn kernels() -> impl Strategy<Value = Option<Kernel>> {
    proptest::option::of(prop_oneof![Just(Kernel::Tent), Just(Kernel::Cubic)])
}

proptest! {
    #[test]
    fn a_range_with_a_margin_is_measured(x in 2_u32..9, y in 2_u32..9, width in 1_u32..9, height in 1_u32..9, after in 2_u32..9, kernel in kernels(), wrap in wraps()) {
        let picture = Size { width: x.wrapping_add(width).wrapping_add(after), height: y.wrapping_add(height).wrapping_add(after) };
        let cut = Cut { origin: Point { x: x.cast_signed(), y: y.cast_signed() }, extent: Size { width, height }, picture };
        prop_assert!(cut.measured(kernel, wrap));
    }

    #[test]
    fn a_range_outside_the_picture_is_not_measured(width in 1_u32..9, height in 1_u32..9, over in 1_u32..9, kernel in kernels(), wrap in wraps()) {
        let picture = Size { width, height };
        let cut = Cut { origin: Point { x: over.cast_signed(), y: 0 }, extent: picture, picture };
        prop_assert!(!cut.measured(kernel, wrap));
    }

    #[test]
    fn inside_is_the_picture_itself(part in parts(), at in 0_u32..50, wrap in wraps()) {
        prop_assert_eq!(part.column(i64::from(at)), i64::from(at).wrapping_add(i64::from(part.origin.x)));
        if at < part.height {
            prop_assert_eq!(part.row(i64::from(at), wrap), Some(i64::from(at).wrapping_add(i64::from(part.origin.y))));
        }
    }

    #[test]
    fn rows_stay_in_the_band(part in parts(), at in -200_i64..200, wrap in wraps()) {
        if let Some(row) = part.row(at, wrap) {
            let top = i64::from(part.origin.y).wrapping_sub(i64::from(part.radius));
            let bottom = i64::from(part.origin.y).wrapping_add(i64::from(part.height)).wrapping_add(i64::from(part.radius));
            prop_assert!(top <= row && row < bottom && 0 <= row && row < i64::from(part.limit));
        }
    }
}
