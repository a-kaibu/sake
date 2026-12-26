use super::{EMBEDDED_CONTENT, Found, find, handle, reads_binary};
use proptest::prelude::*;

use crate::fixture;

proptest! {
    #[test]
    fn the_embedded_signature_is_found_only_when_asked_for(contents in any::<u32>()) {
        let asked = contents & EMBEDDED_CONTENT != 0;
        let (signed, plain) = (fixture::bytes("SIGNED"), fixture::bytes("PLAIN"));
        prop_assert_eq!(matches!(find(&signed, contents), Found::Signed(_)), asked);
        prop_assert_eq!(find(&plain, contents), Found::Absent);
    }

    #[test]
    fn only_the_embedded_signature_means_other_files_have_nothing(file in proptest::collection::vec(any::<u8>(), 0..64)) {
        prop_assert_eq!(find(&file, EMBEDDED_CONTENT), Found::Absent);
    }

    #[test]
    fn binary_is_one_bit(formats in any::<u32>()) {
        prop_assert_eq!(reads_binary(formats), formats & 2 == 2);
    }

    #[test]
    fn handles_never_repeat(a in 0_u32..1_000_000, b in 0_u32..1_000_000) {
        prop_assert_eq!(handle(a) == handle(b), a == b);
        let first = handle(0);
        prop_assert!(handle(a) >= first);
    }
}
