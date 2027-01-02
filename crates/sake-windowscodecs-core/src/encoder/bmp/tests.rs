use proptest::prelude::*;
use sake_image::Size;

use super::*;

fn pixels() -> impl Strategy<Value = Pixel> {
    prop_oneof![Just(Pixel::Index1), Just(Pixel::Index8), Just(Pixel::Bgr565), Just(Pixel::Bgr24), Just(Pixel::Bgra64Fixed)]
}

proptest! {
    #[test]
    fn a_layout_adds_up(width in 1_u32..500, height in 1_u32..500, pixel in pixels(), colors in proptest::collection::vec(any::<u32>(), 1..8)) {
        let size = Size { width, height };
        let (found, head) = headed(size, pixel, ([1, 2], Heading::Info), &colors).map_err(|_| TestCaseError::fail("headed"))?;
        prop_assert!(found.pitch >= found.row);
        prop_assert_eq!(found.pitch % 4, 0);
        prop_assert_eq!(found.pixels, found.pitch.saturating_mul(height));
        let listed = u32::try_from(colors.len()).map_err(|_| TestCaseError::fail("colors"))?;
        let entries = if pixel.indexed() { listed } else if pixel == Pixel::Bgr565 { 3 } else { 0 };
        prop_assert_eq!(found.offset, entries.saturating_mul(4).saturating_add(54));
        prop_assert_eq!(u32::try_from(head.len()).ok(), Some(found.offset));
        let huge = headed(Size { width: u32::MAX, height: u32::MAX }, pixel, ([0, 0], Heading::Info), &[]);
        prop_assert_eq!(huge.map(|_| ()), Err(Refusal::ValueOverflow));
    }

    #[test]
    fn densities_are_rounded(metres in 1_u32..1_000_000) {
        prop_assert_eq!(per_metre(f64::from(metres) * 0.0254), Some(metres));
        prop_assert_eq!(per_metre(0.0), None);
        prop_assert_eq!(per_metre(f64::NAN), None);
        prop_assert_eq!(per_metre(f64::INFINITY), Some(0x7FFF_FFFF));
    }
}
