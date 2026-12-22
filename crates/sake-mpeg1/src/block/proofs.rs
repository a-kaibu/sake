//! 係数の計算の Kani の証明。

use super::{high_product, level};

/// 係数は、16 ビットに巻き戻した積の 1/16 を 0 へ寄せた奇数。積が 0〜15 なら -1、-15〜-1 なら 1。
#[kani::proof]
#[kani::unwind(1)]
fn levels_are_odd() {
    let (doubled, scale, weight): (i16, i16, u8) = kani::any();
    let size = doubled.wrapping_mul(scale).wrapping_mul(i16::from(weight)) / 16;
    let odd = level(doubled, scale, weight);
    assert!(odd & 1 == 1);
    if size & 1 == 1 {
        assert!(odd == size);
    } else if size != 0 {
        assert!(odd.abs() == size.abs() - 1 && (odd > 0) == (size > 0));
    } else {
        assert!(odd == 1 || odd == -1);
    }
}

/// 積の上の半分 h は、h * 65536 <= a * b < (h + 1) * 65536。
#[kani::proof]
#[kani::unwind(1)]
fn high_products_are_floors() {
    let (a, b): (i16, i16) = kani::any();
    let (product, high) = (i64::from(a) * i64::from(b), i64::from(high_product(a, b)));
    assert!(high * 65_536 <= product && product < (high + 1) * 65_536);
}
