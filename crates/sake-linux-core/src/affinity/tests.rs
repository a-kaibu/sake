use proptest::prelude::*;

use super::{accepted, told};
use crate::errno::Errno;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_mask_is_the_one_processor(length in 0_u32..64, wide: bool) {
        match told(length, wide) {
            Ok(mask) => {
                prop_assert_eq!(mask.len(), usize::try_from(length.min(8)).unwrap());
                prop_assert_eq!(accepted(mask), Ok(()));
                prop_assert!(mask.iter().skip(1).all(|byte| *byte == 0));
            }
            Err(errno) => {
                prop_assert_eq!(errno, Errno::Invalid);
                let word = if wide { 8 } else { 4 };
                prop_assert!(length == 0 || !length.is_multiple_of(word));
            }
        }
    }

    #[test]
    fn a_usable_mask_names_the_processor(mask in prop::collection::vec(any::<u8>(), 0..16)) {
        let expected = if mask.first().is_some_and(|first| first % 2 == 1) { Ok(()) } else { Err(Errno::Invalid) };
        prop_assert_eq!(accepted(&mask), expected);
    }
}
