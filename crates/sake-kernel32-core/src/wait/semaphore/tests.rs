//! セマフォの数の検査の試験: 広い整数で符号つきに読み直して比べる。

use super::{Counts, countable};
use proptest::prelude::*;

/// 符号つきに読んだ値。
fn signed(value: u32) -> i64 {
    let value = i64::from(value);
    if value >= 1 << 31 { value.saturating_sub(1 << 32) } else { value }
}

fn count() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..4, 0x7FFF_FFFEu32..0x8000_0002, u32::MAX - 2..=u32::MAX, any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn counts_match_wide_signed_numbers(first in count(), most in count()) {
        prop_assert_eq!(countable(Counts { first, most }), signed(most) >= 1 && (0..=signed(most)).contains(&signed(first)));
    }
}
