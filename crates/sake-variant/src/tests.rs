//! 語の組の性質試験。

use proptest::prelude::*;

use super::Halves;

proptest! {
    /// 下の語と上の語は、64 ビットの値の下と上になる。
    #[test]
    fn joined_keeps_both_words(low: u32, high: u32) {
        let [a, b, c, d] = low.to_le_bytes();
        let [e, f, g, h] = high.to_le_bytes();
        prop_assert_eq!(Halves { low, high }.joined(), u64::from_le_bytes([a, b, c, d, e, f, g, h]));
    }
}
