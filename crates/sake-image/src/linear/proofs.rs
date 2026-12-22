//! 浮動小数の丸めの Kani の証明。

use super::{narrow, whole};

/// 倍精度を単精度へ丸めた値は、最も近い単精度 (中央は偶数) で、言語の変換と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn narrowing_rounds_to_even() {
    let value = f64::from_bits(kani::any());
    kani::assume(value == 0.0 && value.is_sign_positive() || (f64::from(f32::MIN_POSITIVE)..1.0e38).contains(&value));
    #[allow(clippy::as_conversions, clippy::cast_possible_truncation, reason = "言語の変換と比べる")]
    let expected = value as f32;
    assert!(narrow(value).to_bits() == expected.to_bits());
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
