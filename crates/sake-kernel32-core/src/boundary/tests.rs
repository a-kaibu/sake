//! 境界の入口と呼び出しの枠の性質。

use proptest::prelude::*;

use super::{Below, Entry, GATE_FIRST, GATE_LAST, GATE_SLOT, below, entry_below, fixed_gate, gate_at, gate_index, padded};

proptest! {
    #[test]
    fn a_gate_and_its_index_name_each_other(index in 0_usize..0x2000, addr in any::<u32>()) {
        match gate_at(index) {
            Some(at) => {
                prop_assert!((GATE_FIRST..=GATE_LAST).contains(&at));
                prop_assert_eq!(gate_index(at), Some(index));
                prop_assert_eq!(u32::try_from(index).ok().map(fixed_gate), Some(at));
            }
            None => prop_assert!(index >= 0x1000),
        }
        let named = gate_index(addr);
        prop_assert_eq!(named.is_some(), addr >= GATE_FIRST && addr.is_multiple_of(GATE_SLOT));
    }

    #[test]
    fn a_frame_lies_below_its_top(top in any::<u32>(), bytes in any::<u32>(), len in 0_usize..0x1_0000, words in 0_u32..64) {
        let rounded = padded(len).and_then(|rounded| usize::try_from(rounded).ok());
        prop_assert!(rounded.is_some_and(|rounded| rounded >= len && rounded.is_multiple_of(4) && rounded.saturating_sub(len) < 4));
        prop_assert_eq!(below(Below { top, bytes }).wrapping_add(bytes), top);
        prop_assert_eq!(entry_below(Entry { top, words }), below(Below { top, bytes: words.saturating_add(1).saturating_mul(4) }));
    }
}
