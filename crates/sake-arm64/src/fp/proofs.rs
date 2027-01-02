//! 浮動小数点の演算の証明: 検証器 (CBMC) が持つ IEEE 754 の演算と、全ての値で等しい。

use sake_isa::{Operands, QuietNan, Sign};
use super::{Control, Env, Fixed, Precision, Rounding, Status, add, compare, convert, from_fixed, multiply, round_to_integral};
use crate::state::Size;

const NEAREST: Env = Env { control: Control::START, status: Status::CLEAR };

/// 範囲: 全ての倍精度の値の組 (NaN も)。
#[kani::proof]
#[kani::unwind(4)]
fn float_comparisons_agree_with_ieee() {
    let (a, b): (u64, u64) = (kani::any(), kani::any());
    let mut env = NEAREST;
    let expected = f64::from_bits(a).partial_cmp(&f64::from_bits(b));
    assert!(compare(Precision::Double, Operands { a, b }, QuietNan::Passes, &mut env) == expected);
}

/// 範囲: 全ての単精度の値から倍精度へ。
#[kani::proof]
#[kani::unwind(4)]
fn float_widening_agrees_with_ieee() {
    let a: u32 = kani::any();
    let host = f64::from(f32::from_bits(a));
    let mut env = NEAREST;
    let found = convert(Precision::Single, Precision::Double, u64::from(a), Rounding::Nearest, &mut env);
    assert!(if host.is_nan() { f64::from_bits(found).is_nan() } else { found == host.to_bits() });
}

/// 範囲: 全ての倍精度の値から単精度へ、最も近い偶数への丸め。
#[kani::proof]
#[kani::unwind(4)]
fn float_narrowing_agrees_with_ieee() {
    let a: u64 = kani::any();
    let host = f64::from_bits(a) as f32;
    let mut env = NEAREST;
    let found = convert(Precision::Double, Precision::Single, a, Rounding::Nearest, &mut env);
    assert!(if host.is_nan() { found & 0x7FFF_FFFF > 0x7F80_0000 } else { found == u64::from(host.to_bits()) });
}

/// NaN でない単精度の値。
fn number() -> f32 {
    let value = f32::from_bits(kani::any());
    kani::assume(!value.is_nan());
    value
}

/// 単精度の和が等しい。和は順に依らないので、`a` の大きさが `b` 以上の組だけを見る。`cancels` は、符号が違う組か。
fn sums_agree(cancels: bool) {
    let (a, b) = (number(), number());
    kani::assume(a.abs() >= b.abs());
    kani::assume((a.is_sign_negative() != b.is_sign_negative()) == cancels);
    // 無限大どうしの差は NaN で、special_values_follow_the_rules_of_arm が確かめる。
    kani::assume(!(cancels && b.is_infinite()));
    let host = (a + b).to_bits();
    let mut env = NEAREST;
    let found = add(Precision::Single, Operands { a: u64::from(a.to_bits()), b: u64::from(b.to_bits()) }, false, &mut env);
    assert!(found == u64::from(host));
}

/// 範囲: 符号が同じで、一つ目の大きさが二つ目以上の、全ての単精度の値の組。NaN を除く。最も近い偶数への丸め。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(kissat)]
fn float_sums_of_one_sign_agree_with_ieee() {
    sums_agree(false);
}

/// 範囲: 符号が違い、一つ目の大きさが二つ目以上の、全ての単精度の値の組。NaN と、無限大どうしを除く。最も近い偶数への丸め。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(kissat)]
fn float_sums_that_cancel_agree_with_ieee() {
    sums_agree(true);
}

/// 範囲: 全ての倍精度の値の、0 の向きの整数への丸め。
#[kani::proof]
#[kani::unwind(4)]
fn float_rounding_to_integers_agrees_with_ieee() {
    let a: u64 = kani::any();
    let host = f64::from_bits(a).trunc();
    let mut env = NEAREST;
    let found = round_to_integral(Precision::Double, a, Rounding::Zero, false, &mut env);
    assert!(if host.is_nan() { f64::from_bits(found).is_nan() } else { found == host.to_bits() });
}

/// 範囲: 全ての 64 ビットの整数から、符号つきは倍精度へ、符号なしは単精度へ。
#[kani::proof]
#[kani::unwind(4)]
fn floats_from_integers_agree_with_ieee() {
    let value: u64 = kani::any();
    let mut env = NEAREST;
    let fixed = |sign| Fixed { size: Size::X, sign, fraction: 0 };
    assert!(from_fixed(Precision::Double, value, fixed(Sign::Signed), &mut env) == (value.cast_signed() as f64).to_bits());
    assert!(from_fixed(Precision::Single, value, fixed(Sign::Unsigned), &mut env) == u64::from((value as f32).to_bits()));
}

/// 範囲: 全ての単精度の値の組。NaN と、0 と無限大の組を除く。最も近い偶数への丸め。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(kissat)]
fn float_products_agree_with_ieee() {
    let (a, b) = (number(), number());
    // 0 と無限大の積は NaN で、special_values_follow_the_rules_of_arm が確かめる。
    kani::assume(!(a.is_infinite() || b.is_infinite()) || !(a == 0.0 || b == 0.0));
    let host = (a * b).to_bits();
    let mut env = NEAREST;
    let found = multiply(Precision::Single, Operands { a: u64::from(a.to_bits()), b: u64::from(b.to_bits()) }, &mut env);
    assert!(found == u64::from(host));
}
