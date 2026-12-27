use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn the_text_moves_one_pixel_inside_an_edge(edged in any::<bool>(), width in 0u32..2000, left in 0i32..50, right in 0i32..50) {
        let frame = Frame { edged };
        let inset = i64::from(edged);
        prop_assert_eq!(frame.inset(), inset);
        prop_assert_eq!(frame.origin(left), Point { x: i64::from(left).saturating_add(inset), y: inset });
        let taken = i64::from(left).saturating_add(i64::from(right)).saturating_add(inset.saturating_mul(2));
        prop_assert_eq!(frame.room(width, Margins { left, right }), i64::from(width).saturating_sub(taken));
    }
}
