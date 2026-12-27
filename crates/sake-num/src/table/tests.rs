use proptest::prelude::*;

use super::Table;

proptest! {
    #[test]
    fn entries_are_a_stride_apart(base in any::<u32>(), stride in any::<u32>(), index in 0u32..1000) {
        let wide = u64::from(base).wrapping_add(u64::from(index).wrapping_mul(u64::from(stride)));
        prop_assert_eq!(Table { base, stride }.at(index), u32::try_from(wide).ok());
    }
}
