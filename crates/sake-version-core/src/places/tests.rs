use proptest::prelude::*;

use super::{Base, Tree};

proptest! {
    #[test]
    fn copies_follow_the_tree_and_the_mark(block in any::<u32>(), len in 0..65536usize, at in 0..65536usize) {
        let tree = Tree { block: Base(block), len, mark_len: 4 };
        let copy = tree.copy_of(at).unwrap();
        let distance = u32::try_from(at.checked_add(4).unwrap()).unwrap();
        prop_assert_eq!(copy.address, Base(tree.mark().unwrap()).plus(distance));
        prop_assert_eq!(Base(block).plus(copy.offset), copy.address);
    }
}
