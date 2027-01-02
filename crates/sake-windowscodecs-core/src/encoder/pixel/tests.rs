use proptest::prelude::*;

use super::*;

const ALL: [Pixel; 11] = [Pixel::Index1, Pixel::Index4, Pixel::Index8, Pixel::Bgr555, Pixel::Bgr565, Pixel::Bgr24, Pixel::Bgr32, Pixel::Bgra32, Pixel::Pbgra32, Pixel::Rgba64Fixed, Pixel::Bgra64Fixed];

proptest! {
    #[test]
    fn every_pixel_is_chosen_for_its_own_guid(at in 0..ALL.len()) {
        let pixel = ALL.get(at).copied().ok_or_else(|| TestCaseError::fail("pixel"))?;
        prop_assert_eq!(negotiated(pixel.guid()), pixel);
        let known = [1, 4, 8, 16, 24, 32, 64].contains(&pixel.bits());
        prop_assert!(known);
        prop_assert_eq!(pixel.indexed(), pixel.bits() <= 8);
    }

    #[test]
    fn only_rgba_fixed_swaps_red_and_blue(at in 0..ALL.len(), pixels in proptest::collection::vec(any::<[u8; 8]>(), 0..5)) {
        let pixel = ALL.get(at).copied().ok_or_else(|| TestCaseError::fail("pixel"))?;
        let mut row = pixels.concat();
        pixel.store(&mut row);
        let expected: Vec<u8> = pixels
            .iter()
            .flat_map(|&[r0, r1, g0, g1, b0, b1, a0, a1]| {
                if pixel == Pixel::Rgba64Fixed { [b0, b1, g0, g1, r0, r1, a0, a1] } else { [r0, r1, g0, g1, b0, b1, a0, a1] }
            })
            .collect();
        prop_assert_eq!(row, expected);
    }
}
