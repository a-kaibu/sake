use proptest::prelude::*;
use sake_font::design::Extent;

use super::{Simulated, extent, shift, widening};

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
        let as_of = |simulations, sideways| Simulated { simulations, unit, sideways };
        prop_assert_eq!(extent(plain, as_of(0, false)), plain);
        let bold = extent(plain, as_of(1, false));
        prop_assert_eq!(bold.width, width.saturating_add(unit.saturating_add(25).wrapping_div(50)));
        prop_assert_eq!(bold.top, plain.top);
        let oblique = extent(plain, as_of(2, false));
        prop_assert_eq!(oblique.width, width);
        let [left, _, right, _] = oblique.bounds;
        prop_assert!(left <= 10 && right >= 100);
        let lying = extent(plain, as_of(2, true));
        prop_assert_eq!([lying.bounds[0], lying.bounds[2], lying.bounds[1], lying.bounds[3]], [10, 100, low.wrapping_sub(33), high.wrapping_sub(3)]);
        let empty = Extent { bounds: [10, 0, 10, 0], ..plain };
        prop_assert_eq!(extent(empty, as_of(3, true)), empty);
    }
}

proptest! {
    #[test]
    fn boldness_is_a_fiftieth_of_the_em(unit in 1..=u16::MAX - 25) {
        let off = i32::from(widening(unit)).wrapping_mul(50).wrapping_sub(i32::from(unit));
        prop_assert!((-25..=25).contains(&off));
    }
}
