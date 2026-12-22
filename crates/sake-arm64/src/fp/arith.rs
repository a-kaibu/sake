//! 加減乗除・平方根・積和・比較・大小の選択。

use core::cmp::Ordering;

use super::{Env, Kind, Operand, Precision, Rounding, Status, Value, invalid, nans, nonzero, numbers, round, unpack};
use crate::bits::wide128;

/// 二つの正確な値の和を丸める。
///
/// # 契約
/// - 前: どちらの仮数も 2^110 より小さい @caller
/// - 後: 正しく丸めた和。打ち消し合った 0 の符号は、負の無限大へ丸めるときだけ負 @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Precision, Value, Value, &mut Env) -> u64)]
fn sum(precision: Precision, a: Value, b: Value, env: &mut Env) -> u64 {
    let rounding = env.control.rounding;
    let (a, b) = (raised(a), raised(b));
    let (large, small) = if a.exponent >= b.exponent { (a, b) } else { (b, a) };
    let distance = large.exponent.wrapping_sub(small.exponent).cast_unsigned();
    let shifted = small.significand.checked_shr(distance).unwrap_or(0);
    // ずらして落ちたビットを、最下位のビットに残す。仮数の下に 15 ビットの余りがあるので、丸めは変わらない。
    let lost = shifted.checked_shl(distance).unwrap_or(0) != small.significand;
    let shifted = shifted | u128::from(lost);
    let (negative, significand) = if large.negative == small.negative {
        (large.negative, large.significand.wrapping_add(shifted))
    } else if large.significand >= shifted {
        (large.negative, large.significand.wrapping_sub(shifted))
    } else {
        (small.negative, shifted.wrapping_sub(large.significand))
    };
    if significand == 0 {
        return precision.zero(if a.negative == b.negative { a.negative } else { rounding == Rounding::Down });
    }
    round(precision, Value { negative, exponent: large.exponent, significand }, rounding, env)
}

/// 同じ値を、仮数の最上位のビットが 125 番目に来るように書き直す。
///
/// # 契約
/// - 前: 仮数は 2^126 より小さい @caller
/// - 後: 同じ値。0 なら、どの値よりも小さい指数 @test(arithmetic_matches_the_host)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Value) -> Value)]
const fn raised(value: Value) -> Value {
    if value.significand == 0 {
        return Value { exponent: -0x1_0000, ..value };
    }
    let shift = value.significand.leading_zeros().wrapping_sub(2);
    let exponent = value.exponent.wrapping_sub(shift.cast_signed());
    Value { negative: value.negative, exponent, significand: value.significand.wrapping_shl(shift) }
}

/// 二つの値の正確な積。
///
/// # 契約
/// - 前: どちらの仮数も 2^53 より小さい @caller
/// - 後: 積 (仮数は 2^106 より小さい) @test(arithmetic_matches_the_host)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Value, Value) -> Value)]
const fn product(a: Value, b: Value) -> Value {
    Value {
        negative: a.negative != b.negative,
        exponent: a.exponent.wrapping_add(b.exponent),
        significand: a.significand.wrapping_mul(b.significand),
    }
}

/// 和 `a + b`。差は、`b` の符号を変えずに `negate` で求める (NaN の符号は変わらない)。
///
/// # 契約
/// - 後: 正しく丸めた和か差 @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, bool, &mut Env) -> u64)]
pub fn add(precision: Precision, a: u64, b: u64, negate: bool, env: &mut Env) -> u64 {
    let (x, y) = match numbers(precision, a, b, env) {
        Ok(both) => both,
        Err(nan) => return nan,
    };
    let y = Operand { value: Value { negative: y.value.negative != negate, ..y.value }, ..y };
    total(precision, x, y, env)
}

/// NaN でない二つの和。
///
/// # 契約
/// - 後: 正しく丸めた和。符号の違う無限大の和は無効な演算 @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Precision, Operand, Operand, &mut Env) -> u64)]
fn total(precision: Precision, x: Operand, y: Operand, env: &mut Env) -> u64 {
    match (x.is_infinite(), y.is_infinite()) {
        (true, true) if x.value.negative != y.value.negative => invalid(precision, env),
        (true, _) => precision.infinity(x.value.negative),
        (false, true) => precision.infinity(y.value.negative),
        (false, false) => sum(precision, x.value, y.value, env),
    }
}

/// 積 `a × b`。
///
/// # 契約
/// - 後: 正しく丸めた積。0 と無限大の積は無効な演算 @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> u64)]
pub fn multiply(precision: Precision, a: u64, b: u64, env: &mut Env) -> u64 {
    times(precision, a, b, false, env)
}

/// 積 `a × b`。ただし 0 と無限大の積は ±2 (FMULX)。
///
/// # 契約
/// - 後: 正しく丸めた積か、±2 @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> u64)]
pub fn multiply_extended(precision: Precision, a: u64, b: u64, env: &mut Env) -> u64 {
    times(precision, a, b, true, env)
}

/// 積の共通の形。
///
/// # 契約
/// - 後: 正しく丸めた積。0 と無限大の積は、`extended` なら ±2、でなければ無効な演算 @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, bool, &mut Env) -> u64)]
fn times(precision: Precision, a: u64, b: u64, extended: bool, env: &mut Env) -> u64 {
    let (x, y) = match numbers(precision, a, b, env) {
        Ok(both) => both,
        Err(nan) => return nan,
    };
    let value = product(x.value, y.value);
    if (x.is_infinite() && y.is_zero()) || (x.is_zero() && y.is_infinite()) {
        return if extended { precision.zero(value.negative) | small_integer(precision, 2) } else { invalid(precision, env) };
    }
    if x.is_infinite() || y.is_infinite() {
        return precision.infinity(value.negative);
    }
    if value.significand == 0 { precision.zero(value.negative) } else { round(precision, value, env.control.rounding, env) }
}

/// 小さい正の整数 `value` の、形式 `precision` のビット。
///
/// # 契約
/// - 前: 1 から 3 @caller
/// - 後: `value` の値 @test(special_values_follow_the_rules_of_arm)
///
/// 篩型で絞らない: 値のビットの並びで、大きさとしては使わない
#[flux_rs::spec(fn(Precision, u64) -> u64)]
const fn small_integer(precision: Precision, value: u64) -> u64 {
    let mut env = Env { control: super::Control::START, status: Status::CLEAR };
    round(precision, Value { negative: false, exponent: 0, significand: wide128(value) }, Rounding::Nearest, &mut env)
}

/// 商 `a ÷ b`。
///
/// # 契約
/// - 後: 正しく丸めた商。0 どうしと無限大どうしは無効な演算、有限の値を 0 で割ると無限大で DZC が積もる @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> u64)]
pub fn divide(precision: Precision, a: u64, b: u64, env: &mut Env) -> u64 {
    let (x, y) = match numbers(precision, a, b, env) {
        Ok(both) => both,
        Err(nan) => return nan,
    };
    let negative = x.value.negative != y.value.negative;
    if (x.is_infinite() && y.is_infinite()) || (x.is_zero() && y.is_zero()) {
        return invalid(precision, env);
    }
    if x.is_infinite() || y.is_zero() {
        if !x.is_infinite() {
            env.status.raise(Status::DIVIDE);
        }
        return precision.infinity(negative);
    }
    // 割られる数の最上位のビットを 126 番目に置くと、商は 73 ビット以上になる。
    let shift = x.value.significand.leading_zeros().wrapping_sub(1);
    let dividend = x.value.significand.wrapping_shl(shift);
    let (quotient, rest) = (dividend.checked_div(y.value.significand), dividend.checked_rem(y.value.significand));
    match (x.is_zero() || y.is_infinite(), quotient, rest) {
        (false, Some(quotient), Some(rest)) => {
            let exponent = x.value.exponent.wrapping_sub(y.value.exponent).wrapping_sub(shift.cast_signed());
            let significand = quotient | u128::from(rest != 0);
            round(precision, Value { negative, exponent, significand }, env.control.rounding, env)
        }
        _ => precision.zero(negative),
    }
}

/// 平方根。
///
/// # 契約
/// - 後: 正しく丸めた平方根。負の値は無効な演算、−0 は −0 @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> u64)]
pub fn root(precision: Precision, a: u64, env: &mut Env) -> u64 {
    let x = match nonzero(precision, a, env) {
        Ok(x) => x,
        Err(answer) => return answer,
    };
    let Value { negative, exponent, significand } = x.value;
    if negative {
        return invalid(precision, env);
    }
    if x.is_infinite() {
        return precision.infinity(false);
    }
    // 指数が偶数になるように、最上位のビットを 127 番目か 126 番目に置く。根は 64 ビットになる。
    let shift = significand.leading_zeros();
    let shift = if exponent.wrapping_sub(shift.cast_signed()) & 1 == 0 { shift } else { shift.wrapping_sub(1) };
    let square = significand.wrapping_shl(shift);
    let value = square.isqrt();
    let rest = value.wrapping_mul(value) != square;
    let exponent = exponent.wrapping_sub(shift.cast_signed()).wrapping_shr(1);
    // 根は 64 ビットちょうどなので、余りの印を一つ下のビットに置く。
    let significand = value.wrapping_shl(1) | u128::from(rest);
    round(precision, Value { negative: false, exponent: exponent.wrapping_sub(1), significand }, env.control.rounding, env)
}

/// 一度だけ丸める積和 `addend + a × b`。
///
/// # 契約
/// - 後: 正しく丸めた値。静かな NaN に 0 と無限大の積を足すのも無効な演算 @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, u64, &mut Env) -> u64)]
pub fn multiply_add(precision: Precision, addend: u64, a: u64, b: u64, env: &mut Env) -> u64 {
    let (z, x, y) = (unpack(precision, addend, env), unpack(precision, a, env), unpack(precision, b, env));
    let undefined = (x.is_infinite() && y.is_zero()) || (x.is_zero() && y.is_infinite());
    if undefined && z.kind == Kind::Quiet {
        return invalid(precision, env);
    }
    if let Some(nan) = nans(precision, &[z, x, y], env) {
        return nan;
    }
    if undefined {
        return invalid(precision, env);
    }
    let kind = if x.is_infinite() || y.is_infinite() { Kind::Infinity } else { Kind::Finite };
    total(precision, z, Operand { kind, bits: 0, value: product(x.value, y.value) }, env)
}

/// 逆数のニュートン法の一段 `2 − a × b` (FRECPS)。
///
/// # 契約
/// - 後: 一度だけ丸めた値。0 と無限大の積は 0 として扱う @test(steps_and_estimates_follow_their_definitions)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> u64)]
pub fn step_reciprocal(precision: Precision, a: u64, b: u64, env: &mut Env) -> u64 {
    step(precision, (a, b), Value { negative: false, exponent: 1, significand: 1 }, 0, env)
}

/// 平方根の逆数のニュートン法の一段 `(3 − a × b) ÷ 2` (FRSQRTS)。
///
/// # 契約
/// - 後: 一度だけ丸めた値。0 と無限大の積は 0 として扱う @test(steps_and_estimates_follow_their_definitions)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> u64)]
pub fn step_root(precision: Precision, a: u64, b: u64, env: &mut Env) -> u64 {
    step(precision, (a, b), Value { negative: false, exponent: -1, significand: 3 }, 1, env)
}

/// ニュートン法の一段の共通の形 `start − a × b ÷ 2^halvings`。
///
/// # 契約
/// - 後: 一度だけ丸めた値。NaN の `a` は、符号を変えてから伝わる @test(steps_and_estimates_follow_their_definitions)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, (u64, u64), Value, i32, &mut Env) -> u64)]
fn step(precision: Precision, (a, b): (u64, u64), start: Value, halvings: i32, env: &mut Env) -> u64 {
    let (x, y) = (unpack(precision, a ^ precision.sign(), env), unpack(precision, b, env));
    if let Some(nan) = nans(precision, &[x, y], env) {
        return nan;
    }
    let value = product(x.value, y.value);
    if (x.is_infinite() && y.is_zero()) || (x.is_zero() && y.is_infinite()) {
        return round(precision, start, env.control.rounding, env);
    }
    if x.is_infinite() || y.is_infinite() {
        return precision.infinity(value.negative);
    }
    sum(precision, start, Value { exponent: value.exponent.wrapping_sub(halvings), ..value }, env)
}

/// 二つの値を比べる。
///
/// # 契約
/// - 拒む: どちらかが NaN なら `None`。信号を出す NaN か、`signal` なら IOC が積もる
/// - 後: 大小 (0 の符号は区別しない) @test(comparisons_match_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, bool, &mut Env) -> Option<Ordering>)]
pub fn compare(precision: Precision, a: u64, b: u64, signal: bool, env: &mut Env) -> Option<Ordering> {
    let (x, y) = (unpack(precision, a, env), unpack(precision, b, env));
    if x.is_nan() || y.is_nan() {
        if signal || x.kind == Kind::Signaling || y.kind == Kind::Signaling {
            env.status.raise(Status::INVALID);
        }
        return None;
    }
    Some(order(precision, x).cmp(&order(precision, y)))
}

/// NaN でない値の、大小の順の番号。
///
/// # 契約
/// - 後: 値が大きいほど大きく、どちらの 0 も 0 の番号 @test(comparisons_match_the_host)
///
/// 篩型で絞らない: 値の順だけを表す番号
#[flux_rs::spec(fn(Precision, Operand) -> i64)]
const fn order(precision: Precision, x: Operand) -> i64 {
    if x.is_zero() {
        return 0;
    }
    let magnitude = (x.bits & !precision.sign()).cast_signed();
    if x.value.negative { magnitude.wrapping_neg() } else { magnitude }
}

/// 大小の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extreme {
    /// 大きい方を選ぶ (でなければ小さい方)。
    pub largest: bool,
    /// 片方だけが静かな NaN なら、数の方を選ぶ (FMAXNM など)。
    pub number: bool,
}

/// 大きい方か小さい方。
///
/// # 契約
/// - 後: 選んだ値。+0 は −0 より大きい @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, Extreme, u64, u64, &mut Env) -> u64)]
pub fn extreme(precision: Precision, which: Extreme, a: u64, b: u64, env: &mut Env) -> u64 {
    let (mut x, mut y) = (unpack(precision, a, env), unpack(precision, b, env));
    if which.number && (x.kind == Kind::Quiet) != (y.kind == Kind::Quiet) {
        // 静かな NaN を、決して選ばれない無限大に替える。
        let never = unpack(precision, precision.infinity(which.largest), env);
        if x.kind == Kind::Quiet {
            x = never;
        } else {
            y = never;
        }
    }
    if let Some(nan) = nans(precision, &[x, y], env) {
        return nan;
    }
    if x.is_zero() && y.is_zero() {
        let negative = if which.largest { x.value.negative && y.value.negative } else { x.value.negative || y.value.negative };
        return precision.zero(negative);
    }
    let first = match order(precision, x).cmp(&order(precision, y)) {
        Ordering::Greater => which.largest,
        Ordering::Less => !which.largest,
        Ordering::Equal => false,
    };
    let chosen = if first { x } else { y };
    if chosen.is_zero() { precision.zero(chosen.value.negative) } else { chosen.bits }
}
