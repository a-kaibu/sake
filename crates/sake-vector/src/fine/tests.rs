//! 固定小数点の数の性質。

use proptest::prelude::*;

use super::Fine;

proptest! {
    #[test]
    fn times_is_the_product(value in -10000..10000_i32, times in -1000..1000_i32) {
        prop_assert_eq!(Fine::of(value).times(times), Fine::of(value.strict_mul(times)));
    }
}
