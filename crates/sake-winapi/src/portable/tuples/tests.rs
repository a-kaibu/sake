use proptest::prelude::*;

use super::*;
use crate::args::Number;
use crate::portable::TraceHandle;

type Args = (Number, TraceHandle, Number);

proptest! {
    #[test]
    fn a_wide_argument_takes_two_words_from_32_bit(first: u32, handle: u64, last: u32) {
        let slots = [u64::from(first), handle & 0xFFFF_FFFF, handle >> 32, u64::from(last)];
        prop_assert_eq!(<Args as PortableArgs>::ARGS, 4);
        let got = <Args as PortableArgs>::from_slots(&slots, Word::Narrow);
        prop_assert_eq!(got, Some(Ok((Number(first), TraceHandle(handle), Number(last)))));
    }

    #[test]
    fn a_wide_argument_takes_one_slot_from_x64(first: u32, handle: u64, last: u32) {
        let slots = [u64::from(first), handle, u64::from(last)];
        prop_assert_eq!(<Args as PortableArgs>::WIDE_ARGS, 3);
        let got = <Args as PortableArgs>::from_slots(&slots, Word::Wide);
        prop_assert_eq!(got, Some(Ok((Number(first), TraceHandle(handle), Number(last)))));
    }

    #[test]
    fn missing_or_extra_words_are_not_arguments(length in 0_usize..8) {
        let slots = vec![0; length];
        prop_assert_eq!(<Args as PortableArgs>::from_slots(&slots, Word::Narrow).is_some(), length == 4);
    }
}
