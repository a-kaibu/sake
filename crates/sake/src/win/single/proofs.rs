//! 単精度の切り捨ての Kani の証明。

use super::{floor_i32, narrow, trunc_i32};

/// どのビット列でも、31 ビットに収まる値は小数部を除いた整数で、他は符号の側の端。
#[kani::proof]
#[kani::unwind(1)]
fn single_trunc() {
    let value = f32::from_bits(kani::any());
    let made = trunc_i32(value);
    if value.abs() < 2_147_483_648.0 {
        let back = f64::from(made);
        let value = f64::from(value);
        assert!((value - back).abs() < 1.0);
        assert!(made == 0 || (made > 0) == (value > 0.0));
        assert!(back.abs() <= value.abs());
    } else {
        assert!(made == if value.is_sign_negative() { -i32::MAX } else { i32::MAX });
    }
}

/// 倍精度の床は値以下で、値は床に 1 を足した値より小さい。外は端で、NaN は 0。
#[kani::proof]
#[kani::unwind(1)]
fn double_floor() {
    let value = f64::from_bits(kani::any());
    let made = floor_i32(value);
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        assert!(f64::from(made) <= value && value < f64::from(made) + 1.0);
    } else if value.is_nan() {
        assert_eq!(made, 0);
    } else {
        assert_eq!(made, if value < 0.0 { i32::MIN } else { i32::MAX });
    }
}

/// 倍精度の値を丸めた単精度の値は、IEEE 754 の変換と同じ。
#[kani::proof]
#[kani::unwind(1)]
fn double_narrows() {
    let value = f64::from_bits(kani::any());
    let made = narrow(value);
    if value.is_nan() {
        assert!(made.is_nan());
    } else {
        assert_eq!(made.to_bits(), (value as f32).to_bits());
    }
}
