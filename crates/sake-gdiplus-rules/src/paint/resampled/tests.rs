use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_vector::real::Real;

use super::Resampled;

proptest! {
    #[test]
    fn the_drawn_pixels_start_at_the_place(x in 0..200_i32, y in 0..200_i32, width in 1..60_u32, height in 1..60_u32, meter in 900..30000_i32) {
        let dots = Real::from_int(meter) * Real::of(254.0) / Real::of(10000.0);
        let drawn = [width, height].map(|side| Real::from_int(side.cast_signed()) * Real::of(96.0) / dots);
        let mapped = Resampled::new(Point { x, y }, drawn, Size { width, height });
        prop_assert!(mapped.is_some());
        let area = mapped.and_then(Resampled::area);
        prop_assert!(area.is_some_and(|area| area.x == x && area.y == y && area.width >= 0 && area.height >= 0));
    }

    #[test]
    fn drawn_at_the_same_size_every_pixel_is_copied(x in 0..100_i32, y in 0..100_i32, width in 1..40_u32, height in 1..40_u32, column in 0..40_u32, row in 0..40_u32) {
        let drawn = [width, height].map(|side| Real::from_int(side.cast_signed()));
        let mapped = Resampled::new(Point { x, y }, drawn, Size { width, height });
        prop_assert!(mapped.is_some());
        let Some(mapped) = mapped else { return Ok(()) };
        let (left, top) = (x.cast_unsigned().saturating_add(column), y.cast_unsigned().saturating_add(row));
        prop_assert_eq!(mapped.nearest_column(left), (column < width).then_some(i64::from(column)));
        prop_assert_eq!(mapped.nearest_row(top), (row < height).then_some(i64::from(row)));
        prop_assert_eq!(mapped.blend_column(left).map(|blend| (blend.first, blend.weight)), (column < width).then_some((i64::from(column), 0)));
        prop_assert_eq!(mapped.blend_row(top).map(|blend| (blend.first, blend.weight)), (row < height).then_some((i64::from(row), 0)));
    }
}
