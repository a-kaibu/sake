//! 覚える行き先の性質。

use proptest::prelude::*;

use super::{Seen, TARGETS_MOST};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn seen_targets_stay_few_and_distinct(records in prop::collection::vec((0u32..6, 0u32..10), 0..60), most in 1usize..5) {
        let mut seen: Seen<u32> = Seen::new();
        for (at, target) in records {
            seen.record(at, target, most);
            prop_assert!(seen.targets.len() <= most);
            prop_assert!(seen.of(at).len() <= TARGETS_MOST);
            prop_assert!(seen.of(at).contains(&target) || seen.of(at).len() == TARGETS_MOST);
            for list in seen.targets.values() {
                let mut sorted = list.clone();
                sorted.sort_unstable();
                sorted.dedup();
                prop_assert_eq!(sorted.len(), list.len());
            }
        }
    }
}
