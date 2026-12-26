//! 共有メモリの見え方の範囲の性質。

use proptest::prelude::*;

use super::{GRANULARITY, Pixels};

proptest! {
    /// 見え方は刻みの位置から始まり、画素の全ての行を過不足なく含む。
    #[test]
    fn a_view_holds_every_row(stride in 0_u32..0x2_0000, height in 0_u32..0x2_0000, offset: u32) {
        let rows = u64::from(stride).wrapping_mul(u64::from(height));
        match (Pixels { stride, height, offset }).view() {
            Ok(view) => {
                prop_assert_eq!(view.low.checked_rem(GRANULARITY), Some(0));
                prop_assert_eq!(view.low.checked_add(view.inner), Some(offset));
                prop_assert_eq!(u64::from(view.len), rows.wrapping_add(u64::from(view.inner)));
            }
            Err(_) => prop_assert!(rows.wrapping_add(u64::from(offset & GRANULARITY.wrapping_sub(1))) > u64::from(u32::MAX)),
        }
    }
}
