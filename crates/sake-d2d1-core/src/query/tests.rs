use proptest::prelude::*;

use super::{Controls, format_supported, precision_supported};

proptest! {
    #[test]
    fn only_listed_formats_and_precisions(value in 0u32..200) {
        prop_assert!(!format_supported(value) || value <= 91);
        let precise = precision_supported(value);
        prop_assert_eq!(precise, (1..=5).contains(&value));
    }

    #[test]
    fn bad_controls_change_nothing(precision in 0u32..9, width in 0u32..3, height in 0u32..3) {
        let asked = Controls { precision, width, height };
        let after = Controls::FIRST.set(asked);
        let good = precision <= 5 && width != 0 && height != 0;
        prop_assert_eq!(after, if good { asked } else { Controls::FIRST });
    }
}
