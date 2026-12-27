use super::{Format, gray};
use proptest::prelude::*;

proptest! {
    #[test]
    fn the_glyph_index_bit_is_split_off(asked in any::<u32>()) {
        let format = Format::of(asked);
        prop_assert_eq!(format.form & 0x80, 0);
        prop_assert_eq!(format.form | if format.indexed { 0x80 } else { 0 }, asked);
    }

    #[test]
    fn the_gray_grows_with_the_coverage(covered in 0u8..u8::MAX) {
        prop_assert!(gray(covered) <= gray(covered + 1));
        prop_assert_eq!(gray(covered) == 0, covered <= 1);
        prop_assert_eq!(gray(covered) == 255, covered >= 16);
    }
}
