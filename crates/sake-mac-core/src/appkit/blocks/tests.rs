//! ブロックの旗の性質の試験。

use proptest::prelude::*;

use super::Flags;

proptest! {
    /// 静的なブロックは写さず、関数も呼ばない。
    #[test]
    fn a_global_block_stays_where_it_is(bits: u32) {
        let global = Flags(bits | 1 << 28);
        prop_assert!(!global.copied() && !global.helpers());
        let local = Flags(bits & !(1 << 28));
        prop_assert!(local.copied());
        prop_assert_eq!(local.helpers(), bits & (1 << 25) != 0);
    }
}
