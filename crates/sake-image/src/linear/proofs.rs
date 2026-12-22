//! 浮動小数の丸めの Kani の証明。

use super::{narrow, whole};

/// 倍精度を単精度へ丸めた値は、最も近い単精度 (中央は偶数)。
#[kani::proof]
#[kani::unwind(1)]
fn narrowing_rounds_to_even() {
    let value = f64::from_bits(kani::any());
    kani::assume(value == 0.0 && value.is_sign_positive() || (f64::from(f32::MIN_POSITIVE)..1.0e38).contains(&value));
    let near = narrow(value);
    // 隣の単精度との中央は倍精度で正確に表せる。値は二つの中央の間にあり、中央なら仮数が偶数の方。
    let (below, above) = (f64::from(near) + f64::from(near.next_down()), f64::from(near) + f64::from(near.next_up()));
    let twice = value + value;
    let even = near.to_bits() & 1 == 0;
    assert!(if even { below <= twice && twice <= above } else { below < twice && twice < above });
}

/// 整数の部分は、値を超えない最大の整数。
#[kani::proof]
#[kani::unwind(1)]
fn whole_parts_are_floors() {
    let value = f64::from_bits(kani::any());
    kani::assume((0.0..4_294_967_296.0).contains(&value));
    let floor = f64::from(whole(value));
    assert!(floor <= value && value < floor + 1.0);
}
