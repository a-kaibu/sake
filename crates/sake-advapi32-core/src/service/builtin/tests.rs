//! 一覧の性質。

use proptest::prelude::*;

use super::{NAMES, contains};

proptest! {
    #[test]
    fn prop_builtin_names_are_found_in_any_case(at in 0..NAMES.len(), tail in "[!#]{1,3}") {
        let name = NAMES.get(at).expect("ある");
        prop_assert!(contains(name.to_ascii_uppercase().as_bytes()));
        let longer = format!("{name}{tail}");
        prop_assert!(!contains(longer.as_bytes()));
    }
}
