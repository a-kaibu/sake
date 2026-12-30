use proptest::prelude::*;

use super::binary;

proptest! {
    /// 地域 0 の順は、左右を入れ替えれば逆で、等しいのは同じ列だけ。始めの一単位が違えばその値の順。
    #[test]
    fn binary_order_is_total(left: Vec<u8>, right: Vec<u8>) {
        prop_assert_eq!(binary(&left, &right), binary(&right, &left).reverse());
        prop_assert_eq!(binary(&left, &right).is_eq(), left == right);
        if let ([a, b, ..], [c, d, ..]) = (left.as_slice(), right.as_slice()) && (a, b) != (c, d) {
            prop_assert_eq!(binary(&left, &right), (b, a).cmp(&(d, c)));
        }
    }
}
