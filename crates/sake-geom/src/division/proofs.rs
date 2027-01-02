//! 床と天井への除算の Kani の証明。

use super::{ceil_div, floor_div};

/// 床の商 f は f·d ≦ a < (f+1)·d、天井の商 c は (c-1)·d < a ≦ c·d (d が負なら向きが逆)。広い整数で確かめる。
/// 型ごとの本体は同じマクロなので、全ての値を尽くせる i8 で確かめる (i32 以上は乗算の式が SAT に重い)。
#[kani::proof]
#[kani::unwind(1)]
fn division_brackets_the_quotient() {
    let (value, divisor): (i8, i8) = kani::any();
    kani::assume(divisor != 0 && !(value == i8::MIN && divisor == -1));
    let (f, c) = (i16::from(floor_div(value, divisor)), i16::from(ceil_div(value, divisor)));
    let (a, d) = (i16::from(value), i16::from(divisor));
    if d > 0 {
        assert!(f * d <= a && a < (f + 1) * d);
        assert!((c - 1) * d < a && a <= c * d);
    } else {
        assert!(f * d >= a && a > (f + 1) * d);
        assert!((c - 1) * d > a && a >= c * d);
    }
}
