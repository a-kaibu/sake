use proptest::prelude::*;
use sake_font::design::Extent;

use super::{extent, shift, widening};

proptest! {
    #[test]
    fn the_shift_is_the_nearest_sixty_fourth(high in -4000i16..4000) {
        let exact = f64::from(high) * 87.0 / 256.0;
        let error = f64::from(shift(high)) - exact;
        prop_assert!(error > -1.0 / 128.0 && error <= 1.0 / 128.0);
    }

    #[test]
    fn simulations_move_only_their_edges(width in 0u16..4000, low in -500i16..0, high in 0i16..2000, unit in 16u16..4096) {
        let plain = Extent { width, bounds: [10, low, 100, high], height: width, top: 3 };
        prop_assert_eq!(extent(plain, 0, unit), plain);
        let bold = extent(plain, 1, unit);
        prop_assert_eq!(bold.width, width.saturating_add(unit.saturating_add(25).wrapping_div(50)));
        prop_assert_eq!(bold.top, plain.top);
        let oblique = extent(plain, 2, unit);
        prop_assert_eq!(oblique.width, width);
        let [left, _, right, _] = oblique.bounds;
        prop_assert!(left <= 10 && right >= 100);
    }
}

proptest! {
    #[test]
    fn boldness_is_a_fiftieth_of_the_em(unit in 1..=u16::MAX - 25) {
        let off = i32::from(widening(unit)).wrapping_mul(50).wrapping_sub(i32::from(unit));
        prop_assert!((-25..=25).contains(&off));
    }
}
