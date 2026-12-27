use proptest::prelude::*;
use sake_vector::blit::Composite;
use sake_vector::real::Real;

use super::{Aligned, Asked, Numbers, Placement, aligned, asked};

proptest! {
    #[test]
    fn numbers_pick_the_composite(interpolation in 0u32..8, composite in 0u32..16) {
        let answer = asked(Numbers { interpolation, composite });
        if interpolation >= 6 || composite >= 13 {
            prop_assert_eq!(answer, Asked::Invalid);
        } else if interpolation >= 2 {
            prop_assert_eq!(answer, Asked::Interpolation);
        } else if composite >= 11 {
            prop_assert_eq!(answer, Asked::Unmeasured);
        } else {
            prop_assert!(Composite::ALL.iter().any(|how| answer == Asked::Draw(*how)));
        }
    }

    #[test]
    fn only_whole_pixels_are_aligned(x in -20i32..20, quarters in 0i32..4) {
        let one = Real::ONE;
        let offset = Real::from_int(x) + Real::from_int(quarters) * Real::of(0.25);
        let placement = Placement { matrix: [one, Real::ZERO, Real::ZERO, one, Real::ZERO, Real::ZERO], scale: [one; 2], offset: [offset, Real::ZERO], rectangle: None, pixels: [4, 4] };
        let expected = (quarters == 0).then_some(Aligned { origin: [x, 0], part: [0, 0, 4, 4] });
        prop_assert_eq!(aligned(placement), expected);
    }
}
