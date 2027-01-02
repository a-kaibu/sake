use proptest::prelude::*;
use sake_mem::guest::Va;

use super::PointersIn;
use crate::portable::Portable as _;
use crate::word::Word;

proptest! {
    #[test]
    fn prop_elements_are_a_pointer_apart(at in any::<u32>(), index in 0_u32..1000, wide in any::<bool>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let array = PointersIn::from_slot(u64::from(at), width).expect("32 ビットの番地");
        let step = if wide { 8 } else { 4 };
        prop_assert_eq!(array.slot(index), Va::new(at.wrapping_add(index.wrapping_mul(step))));
        prop_assert_eq!(array.is_null(), at == 0);
    }
}
