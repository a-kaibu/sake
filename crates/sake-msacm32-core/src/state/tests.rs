//! 状態の型の性質。

use proptest::prelude::*;

use super::{Added, Tag};
use crate::script::Whom;

proptest! {
    #[test]
    fn prop_the_largest_size_of_a_known_tag(sizes in proptest::collection::vec((0_u32..4, 0_u32..100), 0..6), asked in 0_u32..4) {
        let tags: Vec<Tag> = sizes.iter().map(|&(tag, size)| Tag { tag, size }).collect();
        let added = Added { whom: Whom { procedure: 0, module: 0, owner: 0, instance: 0 }, global: false, support: 0, tags };
        let known = sizes.iter().filter(|(tag, _)| *tag == asked).map(|(_, size)| *size).max();
        prop_assert_eq!(added.handles(asked), known.is_some());
        prop_assert_eq!(added.size(Some(asked)), known);
        prop_assert_eq!(added.size(None), sizes.iter().map(|(_, size)| *size).max());
    }
}
