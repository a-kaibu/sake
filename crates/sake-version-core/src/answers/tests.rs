//! 版の情報の大きさと文字の性質。

use proptest::prelude::*;

use super::{ascii_unit, full_size};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 全ての大きさは資源の長さの 2 倍 + 4。
    #[test]
    fn a_buffer_holds_the_copy_the_mark_and_the_ansi_copy(len in 0u32..=0xFFFF) {
        prop_assert_eq!(full_size(len), len.saturating_mul(2).saturating_add(4));
    }

    #[test]
    fn only_ascii_units_become_bytes(unit in any::<u16>()) {
        prop_assert_eq!(ascii_unit(unit), u8::try_from(unit).ok().filter(u8::is_ascii));
    }
}
