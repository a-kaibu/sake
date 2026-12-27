use proptest::prelude::*;

use super::parent;

proptest! {
    #[test]
    fn the_parent_of_a_child_is_its_directory(names in prop::collection::vec("[a-z.]{1,3}", 1..4), child in "[a-z]{1,3}", absolute: bool, trailing in 0_usize..3) {
        let root = if absolute { "/" } else { "" };
        let directory = format!("{root}{}", names.join("/"));
        let path = format!("{directory}//{child}{}", "/".repeat(trailing));
        prop_assert_eq!(parent(path.as_bytes()), directory.into_bytes());
        prop_assert_eq!(parent(child.as_bytes()), b".".to_vec());
        prop_assert_eq!(parent(format!("/{child}").as_bytes()), b"/".to_vec());
    }
}
