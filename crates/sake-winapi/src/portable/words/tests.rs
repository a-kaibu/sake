use proptest::prelude::*;

use super::{MessageLparam, MessageWparam};
use crate::portable::Portable;
use crate::word::Word;

proptest! {
    #[test]
    fn a_wide_call_keeps_the_whole_word(slot: u64) {
        prop_assert_eq!(MessageWparam::from_slot(slot, Word::Wide).ok(), Some(MessageWparam(slot)));
        prop_assert_eq!(MessageLparam::from_slot(slot, Word::Wide).ok(), Some(MessageLparam(slot)));
    }

    #[test]
    fn a_narrow_call_extends_its_word(slot: u64) {
        let low = u32::try_from(slot & u64::from(u32::MAX)).unwrap();
        prop_assert_eq!(MessageWparam::from_slot(slot, Word::Narrow).ok(), Some(MessageWparam(u64::from(low))));
        let signed = i64::from(low.cast_signed()).cast_unsigned();
        prop_assert_eq!(MessageLparam::from_slot(slot, Word::Narrow).ok(), Some(MessageLparam(signed)));
    }
}
