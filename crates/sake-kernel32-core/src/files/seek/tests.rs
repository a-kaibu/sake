//! 位置の計算の性質。

use proptest::prelude::*;

use super::{Halves, join, moved, split};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 半分に分けて繋ぐと元に戻る。
    #[test]
    fn halves_join_back(value in any::<u64>()) {
        let (low, high) = split(value);
        prop_assert_eq!(join(Halves { low, high }), value);
    }

    /// 動いた先は、和が 0 以上で符号つきの 64 ビットに収まるときだけある。
    #[test]
    fn a_move_is_the_sum_when_it_is_a_signed_position(origin in any::<u64>(), distance in any::<i64>()) {
        let sum = i128::from(origin).saturating_add(i128::from(distance));
        prop_assert_eq!(moved(origin, distance).map(i128::from), (0..=i128::from(i64::MAX)).contains(&sum).then_some(sum));
    }
}
