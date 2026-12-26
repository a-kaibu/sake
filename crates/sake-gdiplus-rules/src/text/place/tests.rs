use super::{Across, Along, Column, Indent, Snapped, Stack, Tail, Under};
use crate::text::measure::whole;
use proptest::prelude::*;
use sake_vector::real::Real;

/// 整数の値の実数。
fn real(value: i16) -> Real {
    Real::from_int(i32::from(value))
}

proptest! {
    #[test]
    fn a_scaled_position_is_the_left_edge_plus_the_length_times_the_dots(left in -1000i16..1000, along in -1000i16..1000, dots in 1i16..8) {
        let across = Across { left: real(left), dots: real(dots) };
        let at = across.at(real(along));
        prop_assert!(across.moved(real(along)).at(Real::ZERO).equals(at));
        prop_assert!(at.equals(Real::from_int(i32::from(left).wrapping_add(i32::from(along)).wrapping_mul(i32::from(dots)))));
    }

    #[test]
    fn a_whole_height_puts_the_base_that_far_below_the_top(top in -1000i16..1000, above in 0i16..500, dots in 1i16..5) {
        let base = Snapped { top: real(top), dots: real(dots) }.base(real(above));
        prop_assert!(base.equals(Real::from_int(i32::from(top).wrapping_add(i32::from(above)).wrapping_mul(i32::from(dots)))));
    }

    #[test]
    fn positions_in_a_line_keep_their_order_and_start_after_half_the_margins(shift in -500i32..500, margins in 0i32..200, x in 0i64..1000, more in 0i64..1000) {
        let column = Column { left: Real::ZERO, fineness: Real::ONE, dots: Real::ONE, from: 0 }.indented(Indent { shift, margins });
        prop_assert_eq!(column.from, i64::from(shift.wrapping_add(margins.wrapping_div(2))));
        let (first, later) = (column.across(x), column.across(x.wrapping_add(more)));
        prop_assert!(first.zip(later).is_some_and(|(first, later)| whole(first) <= whole(later)));
        prop_assert!(column.across(i64::from(i32::MAX).wrapping_add(1000)).is_none());
    }

    #[test]
    fn the_next_line_starts_where_this_one_ends(top in -500i16..500, above in 0i16..100, line in 0i32..100, down in 0i32..1000) {
        let stack = Stack { top: real(top), fineness: Real::ONE, dots: Real::ONE, above: real(above), line };
        let next = stack.next(down);
        prop_assert_eq!(next, down.checked_add(line));
        let (_, bottom) = stack.edges(down);
        let (upper, _) = stack.edges(down.wrapping_add(line));
        prop_assert!(bottom.equals(upper));
        prop_assert!(stack.base(down).equals(Real::from_int(i32::from(top).wrapping_add(down).wrapping_add(i32::from(above)))));
        prop_assert!(stack.next(i32::MAX).is_none() || line == 0);
    }

    #[test]
    fn a_line_below_the_base_moves_with_the_dots(base in -500i16..500, down in -100i16..100, width in 1i16..50, dots in 1i16..5) {
        let under = Under { base: real(base), dots: real(dots) };
        prop_assert!(under.level(real(down)).equals(Real::from_int(i32::from(base).wrapping_add(i32::from(down).wrapping_mul(i32::from(dots))))));
        prop_assert!(under.width(real(width)).equals(Real::from_int(i32::from(width).wrapping_mul(i32::from(dots)))));
    }

    #[test]
    fn widths_add_up(widths in prop::collection::vec(-1000i32..1000, 0..32)) {
        let along = widths.iter().fold(Along::default(), |along, width| along.past(*width));
        prop_assert_eq!(along.0, widths.iter().fold(0_i32, |sum, width| sum.wrapping_add(*width)));
    }

    #[test]
    fn the_ends_stay_inside_the_letters(start in 0usize..100, length in 0usize..100, ruled in 0usize..100, breaks in 0usize..100) {
        let ruled = ruled.min(length);
        let breaks = breaks.min(length);
        let stops = Tail { ruled, breaks }.stops(&(start..start.wrapping_add(length)));
        prop_assert_eq!(stops.ruled, start.wrapping_add(ruled));
        prop_assert_eq!(stops.printed, start.wrapping_add(length).wrapping_sub(breaks));
    }
}
