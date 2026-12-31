use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn only_paired_line_ends_are_read_back(lines in proptest::collection::vec("[a-z]{0,3}", 1..5), lone in prop_oneof![Just("\r"), Just("\n")]) {
        let paired = lines.join("\r\n");
        prop_assert!(paired_lines(paired.as_bytes()));
        prop_assert_eq!(length_with_pairs(paired.as_bytes()), Some(paired.len()));
        let broken = lines.join(lone);
        prop_assert_eq!(paired_lines(broken.as_bytes()), lines.len() == 1);
        prop_assert_eq!(length_with_pairs(broken.as_bytes()), Some(paired.len()));
        prop_assert_eq!(length_with_pairs(b"one\r\r\n"), None);
    }
}
