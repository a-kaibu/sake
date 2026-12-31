use proptest::prelude::*;

use super::{END, HEAP, SoleHeap};
use crate::alloc::Blocks;
use crate::guest::Va;

proptest! {
    /// 取ったブロックは重ならず、放すまで頼んだ大きさを答え、0 で埋める頼みは中身だけを 0 にする。
    #[test]
    fn blocks_are_apart_and_remember_their_size(asks in prop::collection::vec((0u32..0x900, any::<bool>()), 1..12)) {
        let mut heap = SoleHeap::new();
        let mut end = HEAP;
        for (size, zeroed) in asks {
            let Some(start) = heap.take(size, zeroed).unwrap() else {
                prop_assert!(end.saturating_add(size).saturating_add(32) > END);
                continue;
            };
            prop_assert!(start >= end);
            end = start.saturating_add(size);
            prop_assert_eq!(heap.size(start).unwrap(), Some(size));
            if zeroed {
                prop_assert!(heap.read(Va::new(start), size).iter().all(|byte| *byte == 0));
                prop_assert_eq!(heap.read(Va::new(end), 1), vec![0xCC]);
            }
            if size % 2 == 0 {
                prop_assert!(heap.give(start).unwrap());
                prop_assert_eq!(heap.size(start).unwrap(), None);
                prop_assert!(!heap.give(start).unwrap());
            }
        }
    }
}
