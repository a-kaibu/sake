//! x87 の対数と指数の命令 (FYL2X・FYL2XP1・F2XM1) が止まらないこと。値の正しさは実機と libm との比較
//! (x87_instructions_match_the_real_cpu・math_matches_the_host_libm_within_an_ulp)。

use super::Wide;
use crate::f80::{F80, Rounding};

/// 本物の値がとる範囲の任意の値: 絶対値は 2^-20000 から 2^20 (80 ビットの値の log2 は ±16446 に、|t| ≤ ln 2 の
/// e^t - 1 は 1 未満に収まり、どちらも最も小さい 80 ビットの値 2^-16445 より小さくならない)。
fn any_in_range() -> Wide {
    let exponent: i32 = kani::any();
    kani::assume((-20_000..=20).contains(&exponent));
    Wide::new(kani::any(), exponent, kani::any())
}

/// 展開した級数の代わり: 範囲の任意の値。どんな値でも止まらないなら、本物の値でも止まらない。
fn any_series(_t: Wide) -> Wide {
    any_in_range()
}

/// log2 の代わり: 範囲の任意の値。
fn any_log(_x: F80) -> Wide {
    any_in_range()
}

/// FYL2X・FYL2XP1・F2XM1 が任意の 80 ビットの値と方向で止まらない (級数と log の値は任意に置き換える。値は
/// 実機と libm の比較)。
#[kani::proof]
#[kani::unwind(1)]
#[kani::stub(super::expm1, any_series)]
#[kani::stub(super::log2, any_log)]
#[kani::stub(super::log2_plus_one, any_log)]
fn f80_log_and_exp_never_panic() {
    let rounding = Rounding::from_control(kani::any());
    let _ = F80 { significand: kani::any(), sign_exponent: kani::any() }.log2_times(F80 { significand: kani::any(), sign_exponent: kani::any() }, kani::any(), rounding);
    let _ = F80 { significand: kani::any(), sign_exponent: kani::any() }.exp2_minus_1(rounding);
}
