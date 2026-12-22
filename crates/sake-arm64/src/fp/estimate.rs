//! 逆数と平方根の逆数の、8 ビットの見積もり。答えは仕様が一つに決めている。

use super::{Env, Precision, Status, invalid, nans, overflowed, unpack};
use crate::bits::{low32, ones, wide};

/// 仮数の見積もり: 256 から 511 の `scaled` (0.5 から 1 の値を 512 倍したもの) の逆数。
///
/// # 契約
/// - 前: 256 から 511 @caller
/// - 後: 256 から 511 の、逆数を 256 倍した値 @test(steps_and_estimates_follow_their_definitions)
///
/// 篩型で絞らない: 仕様の整数の式で、範囲は契約の前提が決める
#[flux_rs::spec(fn(u64) -> u64)]
const fn reciprocal(scaled: u64) -> u64 {
    let doubled = scaled.wrapping_mul(2).wrapping_add(1);
    match (1u64 << 19).checked_div(doubled) {
        Some(quotient) => quotient.wrapping_add(1).wrapping_shr(1),
        None => 0,
    }
}

/// 仮数の見積もり: 128 から 511 の `scaled` (0.25 から 1 の値を 512 倍したもの) の平方根の逆数。
///
/// # 契約
/// - 前: 128 から 511 @caller
/// - 後: 256 から 511 の、平方根の逆数を 256 倍した値 @test(steps_and_estimates_follow_their_definitions)
///
/// 篩型で絞らない: 仕様の整数の式で、範囲は契約の前提が決める
#[flux_rs::spec(fn(u64) -> u64)]
const fn reciprocal_root(scaled: u64) -> u64 {
    let middle = if scaled < 256 { scaled.wrapping_mul(2).wrapping_add(1) } else { (scaled | 1).wrapping_mul(2) };
    // middle × b² が 2^28 より小さい最大の b。
    let largest = match 0x0FFF_FFFFu64.checked_div(middle) {
        Some(square) => square.isqrt(),
        None => 0,
    };
    largest.wrapping_add(1).wrapping_shr(1)
}

/// 仮数の欄を 52 ビットに揃えた値と、指数の欄。
///
/// # 契約
/// - 後: 仮数の欄 (最上位がビット 51) と指数の欄 @test(steps_and_estimates_follow_their_definitions)
///
/// 篩型で絞らない: 欄のビットの並びで、範囲は形式が決める
#[flux_rs::spec(fn(Precision, u64) -> (u64, i32))]
const fn fields(precision: Precision, bits: u64) -> (u64, i32) {
    let fraction = precision.fraction();
    let mantissa = (bits & ones(fraction)).wrapping_shl(52u32.wrapping_sub(fraction));
    (mantissa, low32(bits.wrapping_shr(fraction) & precision.top()).cast_signed())
}

/// 52 ビットの仮数の欄と指数の欄から作る正の値。
///
/// # 契約
/// - 後: 形式 `precision` のビット @test(steps_and_estimates_follow_their_definitions)
///
/// 篩型で絞らない: 欄のビットの並びで、範囲は形式が決める
#[flux_rs::spec(fn(Precision, u64, i32) -> u64)]
const fn joined(precision: Precision, mantissa: u64, exponent: i32) -> u64 {
    let fraction = precision.fraction();
    wide(exponent.cast_unsigned()).wrapping_shl(fraction) | mantissa.wrapping_shr(52u32.wrapping_sub(fraction))
}

/// 逆数の見積もり (FRECPE)。
///
/// # 契約
/// - 後: 仕様の見積もり。0 は無限大で DZC、大きすぎる答えは上位桁あふれ、FZ で小さすぎる答えは 0 で UFC @test(steps_and_estimates_follow_their_definitions)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> u64)]
pub fn estimate_reciprocal(precision: Precision, bits: u64, env: &mut Env) -> u64 {
    let x = unpack(precision, bits, env);
    if let Some(nan) = nans(precision, &[x], env) {
        return nan;
    }
    let negative = x.value.negative;
    if x.is_infinite() {
        return precision.zero(negative);
    }
    if x.is_zero() {
        env.status.raise(Status::DIVIDE);
        return precision.infinity(negative);
    }
    let (mut mantissa, mut exponent) = fields(precision, bits);
    if exponent == 0 && mantissa.wrapping_shr(50) == 0 {
        env.status.raise(Status::OVERFLOW);
        env.status.raise(Status::INEXACT);
        return overflowed(precision, negative, env.control.rounding);
    }
    let twice = precision.bias().wrapping_mul(2);
    if env.control.flush && exponent >= twice.wrapping_sub(1) {
        env.status.raise(Status::UNDERFLOW);
        return precision.zero(negative);
    }
    if exponent == 0 {
        // 非正規化数を、最上位のビットが欄の外へ出るまでずらす。
        let shift = if mantissa.wrapping_shr(51) == 0 { 2 } else { 1 };
        exponent = 1i32.wrapping_sub(shift);
        mantissa = mantissa.wrapping_shl(shift.cast_unsigned()) & ones(52);
    }
    let estimate = reciprocal(256 | mantissa.wrapping_shr(44));
    let mantissa = (estimate & 0xFF).wrapping_shl(44);
    let (mantissa, exponent) = match twice.wrapping_sub(1).wrapping_sub(exponent) {
        0 => ((1u64 << 51) | mantissa.wrapping_shr(1), 0),
        -1 => ((1u64 << 50) | mantissa.wrapping_shr(2), 0),
        exponent => (mantissa, exponent),
    };
    precision.zero(negative) | joined(precision, mantissa, exponent)
}

/// 平方根の逆数の見積もり (FRSQRTE)。
///
/// # 契約
/// - 後: 仕様の見積もり。0 は同じ符号の無限大で DZC、負の値は無効な演算 @test(steps_and_estimates_follow_their_definitions)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> u64)]
pub fn estimate_root(precision: Precision, bits: u64, env: &mut Env) -> u64 {
    let x = unpack(precision, bits, env);
    if let Some(nan) = nans(precision, &[x], env) {
        return nan;
    }
    if x.is_zero() {
        env.status.raise(Status::DIVIDE);
        return precision.infinity(x.value.negative);
    }
    if x.value.negative {
        return invalid(precision, env);
    }
    if x.is_infinite() {
        return precision.zero(false);
    }
    let (mut mantissa, mut exponent) = fields(precision, bits);
    if exponent == 0 {
        let shift = mantissa.leading_zeros().wrapping_sub(11);
        mantissa = mantissa.wrapping_shl(shift) & ones(52);
        exponent = 1i32.wrapping_sub(shift.cast_signed());
    }
    let scaled = if exponent & 1 == 0 { 256 | mantissa.wrapping_shr(44) } else { 128 | mantissa.wrapping_shr(45) };
    let estimate = reciprocal_root(scaled);
    let exponent = precision.bias().wrapping_mul(3).wrapping_sub(1).wrapping_sub(exponent).wrapping_shr(1);
    joined(precision, (estimate & 0xFF).wrapping_shl(44), exponent)
}

/// 逆数の指数の見積もり (FRECPX): 仮数が 0 で、指数の欄を反転した値。
///
/// # 契約
/// - 後: 同じ符号の、仮数が 0 の値。指数の欄が 0 なら、有限の最大の指数 @test(steps_and_estimates_follow_their_definitions)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> u64)]
pub fn exponent_reciprocal(precision: Precision, bits: u64, env: &mut Env) -> u64 {
    let x = unpack(precision, bits, env);
    if let Some(nan) = nans(precision, &[x], env) {
        return nan;
    }
    let field = bits.wrapping_shr(precision.fraction()) & precision.top();
    let field = if field == 0 { precision.top().wrapping_sub(1) } else { field ^ precision.top() };
    precision.zero(x.value.negative) | field.wrapping_shl(precision.fraction())
}

/// 符号なし固定小数点の逆数の見積もり (URECPE)。
///
/// # 契約
/// - 後: 仕様の見積もり。0.5 より小さければ全て 1 @test(steps_and_estimates_follow_their_definitions)
///
/// 篩型で絞らない: 固定小数点のビットの並びで、下位 32 ビットだけを読む
#[flux_rs::spec(fn(u64) -> u64)]
#[must_use]
pub const fn integer_reciprocal(value: u64) -> u64 {
    let scaled = value.wrapping_shr(23) & 0x1FF;
    if scaled < 256 { 0xFFFF_FFFF } else { reciprocal(scaled).wrapping_shl(23) }
}

/// 符号なし固定小数点の平方根の逆数の見積もり (URSQRTE)。
///
/// # 契約
/// - 後: 仕様の見積もり。0.25 より小さければ全て 1 @test(steps_and_estimates_follow_their_definitions)
///
/// 篩型で絞らない: 固定小数点のビットの並びで、下位 32 ビットだけを読む
#[flux_rs::spec(fn(u64) -> u64)]
#[must_use]
pub const fn integer_root(value: u64) -> u64 {
    let scaled = value.wrapping_shr(23) & 0x1FF;
    if scaled < 128 { 0xFFFF_FFFF } else { reciprocal_root(scaled).wrapping_shl(23) }
}
