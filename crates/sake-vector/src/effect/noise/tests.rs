use proptest::prelude::*;

use super::Turbulence;
use crate::real::Real;

proptest! {
    #[test]
    fn large_seeds_are_clamped(seed in 10_000u32..) {
        let drawn = |seed| Turbulence { size: [3, 3], frequency: [Real::of(0.25); 2], seed, ..Turbulence::DEFAULT }.laid().map(|(image, _)| image);
        prop_assert_eq!(drawn(seed), drawn(10_000));
    }

    #[test]
    fn only_measured_values_are_drawn(width in 0u32..9, octaves in 0u32..6, frequency in prop::sample::select(vec![0.1f32, 0.125, 0.25, 0.5, 1.0]), stitched in any::<bool>()) {
        let noise = Turbulence { size: [width, 4], frequency: [Real::of(frequency), Real::of(0.25)], octaves, stitched, ..Turbulence::DEFAULT };
        let dyadic = [0.125, 0.25, 0.5].contains(&frequency);
        let whole = [8, 4, 2].iter().zip([0.125f32, 0.25, 0.5]).any(|(step, held)| held == frequency && width.is_multiple_of(*step));
        let expected = width > 0 && (1..=4).contains(&octaves) && dyadic && (!stitched || whole);
        let drawn = noise.laid().map(|(image, origin)| (image.pixels(), origin));
        prop_assert_eq!(drawn, expected.then_some(([width, 4], [0, 0])));
    }
}
