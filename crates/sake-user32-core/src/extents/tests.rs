use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::*;

proptest! {
    #[test]
    fn rows_stack_downwards(top in -1000..1000_i64, height: u32) {
        prop_assert_eq!(row_bottom(top, height), top.wrapping_add(i64::from(height)));
    }

    #[test]
    fn heights_add_up(heights in proptest::collection::vec(0..1000_u32, 0..8), top in -1000..1000_i32) {
        let sum: u32 = heights.iter().sum();
        prop_assert_eq!(total_height(heights.iter().copied()), i32::try_from(sum).ok());
        prop_assert_eq!(total_height([u32::MAX]), None);
        prop_assert_eq!(row_span(top, sum), Some((top, top.wrapping_add(sum.cast_signed()))));
        prop_assert_eq!(row_span(i32::MAX, 1), None);
    }

    #[test]
    fn lines_multiply_the_height(line in 0..100_i32, lines in 0..100_usize) {
        prop_assert_eq!(lines_height(line, lines), i32::try_from(lines).ok().map(|lines| line.wrapping_mul(lines)));
        prop_assert_eq!(lines_height(i32::MAX, 2), None);
    }

    #[test]
    fn a_box_ends_after_its_size(x in -1000..1000_i32, y in -1000..1000_i32, width in 0..1000_i32, height in 0..1000_i32) {
        let found = box_at(Point { x, y }, Size { width, height });
        prop_assert_eq!(found, Some(Rect { left: x, top: y, right: x.wrapping_add(width), bottom: y.wrapping_add(height) }));
        prop_assert_eq!(box_at(Point { x: i32::MAX, y }, Size { width: 1, height }), None);
    }

    #[test]
    fn a_width_is_the_distance(left in -1000..1000_i32, right in -1000..1000_i32) {
        prop_assert_eq!(width_between(Point { x: left, y: right }), Some(right.wrapping_sub(left)));
        prop_assert_eq!(width_between(Point { x: i32::MIN, y: 1 }), None);
    }

    #[test]
    fn wide_text_takes_two_bytes_a_unit(units in 0..10_000_usize) {
        prop_assert_eq!(wide_bytes(units), units.wrapping_mul(2));
        prop_assert_eq!(wide_room(units).map(u64::from), u64::try_from(units).ok().map(|units| units.wrapping_add(1).wrapping_mul(2)));
        prop_assert_eq!(wide_room(usize::MAX), None);
    }

    #[test]
    fn an_origin_moves_back(x: i32, y: i32) {
        let back = negated(negated(Point { x, y }));
        prop_assert_eq!((back.x, back.y), (x, y));
    }

    #[test]
    fn a_side_is_cut_by_the_room(from in 0..1000_i64, len in 1..1000_i64, room in 0..3000_u32, edge in 0..5_i64) {
        let to = from.wrapping_add(len);
        let seen = to.min(i64::from(room)).wrapping_sub(from);
        prop_assert_eq!(visible_side(Point { x: from, y: to }, room).map(i64::from), (seen > 0).then_some(seen));
        prop_assert_eq!(visible_side(Point { x: -1, y: to }, room), None);
        prop_assert_eq!(inner_far(Point { x: from, y: to }, edge), len.wrapping_sub(edge));
    }
}
