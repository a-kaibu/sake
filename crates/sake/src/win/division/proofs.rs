//! 床と天井への除算の Kani の証明。

use super::{ceil_div, floor_div};

/// 床の商 f は f·d ≦ a < (f+1)·d、天井の商 c は (c-1)·d < a ≦ c·d (d が負なら向きが逆)。広い整数で確かめる。
#[kani::proof]
fn division_brackets_the_quotient() {
    let (value, divisor): (i32, i32) = kani::any();
    kani::assume(divisor != 0 && !(value == i32::MIN && divisor == -1));
    let (f, c) = (i64::from(floor_div(value, divisor)), i64::from(ceil_div(value, divisor)));
    let (a, d) = (i64::from(value), i64::from(divisor));
    if d > 0 {
        assert!(f * d <= a && a < (f + 1) * d);
        assert!((c - 1) * d < a && a <= c * d);
    } else {
        assert!(f * d >= a && a > (f + 1) * d);
        assert!((c - 1) * d > a && a >= c * d);
    }
}
