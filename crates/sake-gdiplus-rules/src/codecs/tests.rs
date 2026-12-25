use proptest::prelude::*;

use super::{DECODERS, ENCODERS, written};

#[test]
fn the_written_bytes_have_the_measured_lengths() {
    assert_eq!(written(DECODERS, 0).map(|bytes| bytes.len()), Some(1496));
    assert_eq!(written(ENCODERS, 0).map(|bytes| bytes.len()), Some(916));
}

proptest! {
    #[test]
    fn the_answer_fits_in_the_asked_size(base in 0_u32..0x7000_0000) {
        for list in [DECODERS, ENCODERS] {
            prop_assert!(written(list, base).is_some_and(|bytes| bytes.len() <= list.size()));
        }
    }

    #[test]
    fn an_answer_past_the_end_of_memory_is_refused(base in 0xffff_fff0_u32..=u32::MAX) {
        prop_assert_eq!(written(ENCODERS, base), None);
    }
}
