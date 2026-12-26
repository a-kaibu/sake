//! 大域ヒープの大きさとハンドルの性質。

use proptest::prelude::*;

use super::{block_size, handle, head};

#[test]
fn an_empty_block_takes_one_unit() {
    assert_eq!(block_size(0).map(core::num::NonZeroU32::get), Some(16));
    assert_eq!(block_size(17).map(core::num::NonZeroU32::get), Some(32));
    assert_eq!(block_size(u32::MAX), None);
}

proptest! {
    #[test]
    fn a_size_is_rounded_up_to_the_unit(size in any::<u32>()) {
        // 広い整数で数えた切り上げと比べる。
        let want = u64::from(size.max(1)).div_ceil(16).saturating_mul(16);
        prop_assert_eq!(block_size(size).map(|rounded| u64::from(rounded.get())), u32::try_from(want).ok().map(u64::from));
    }

    #[test]
    fn a_handle_names_the_head_of_its_block(index in any::<u16>(), movable in any::<bool>(), upper in any::<u16>()) {
        let selector = index | 1;
        let found = handle(selector, movable);
        prop_assert_eq!(head(u32::from(found) | (u32::from(upper) << 16)), selector);
        prop_assert_eq!(head(u32::from(selector)), selector);
        prop_assert_eq!(found == selector, !movable);
    }
}
