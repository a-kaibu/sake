//! 単精度の切り捨ての Kani の証明。

use super::trunc_i32;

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
