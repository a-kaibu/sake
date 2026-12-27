//! 浮動小数点の算術を、Arm の規則でソフトウェアで正しく丸める。
//!
//! 丸めの方向・非正規化数を 0 にするか・既定の NaN だけを返すかは FPCR ([`Control`]) が決め、起きた例外は
//! FPSR ([`Status`]) に積もる。例外で命令が止まることは無い (止める機能を持たない CPU である)。
//! 小ささは丸める前に判定する。NaN は、信号を出す NaN を先に、同じ種類なら先のオペランドを選んで静かにする。
//!
//! 値は、整数の仮数と 2 の指数の組 ([`Value`]) として正確に計算し、最後に一度だけ丸める ([`round`])。

use crate::bits::{low32, low64, ones, wide, wide128};

mod arith;
mod convert;
mod estimate;
mod order;
mod control;
mod format;
mod rounding;

use self::rounding::{drop_bits, overflowed, round};
pub use self::control::{Control, Env, Rounding, Status};
pub use self::format::Precision;
pub use self::order::{Extreme, compare, extreme};
pub use self::arith::{add, divide, multiply, multiply_add, multiply_extended, root, step_reciprocal, step_root};
pub use self::convert::{Fixed, convert, from_fixed, round_to_integral, to_fixed};
pub use self::estimate::{estimate_reciprocal, estimate_root, exponent_reciprocal, integer_reciprocal, integer_root};

/// 値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 0 (0 として読んだ非正規化数を含む)。
    Zero,
    /// 0 でない有限の値。
    Finite,
    /// 無限大。
    Infinity,
    /// 静かな NaN。
    Quiet,
    /// 信号を出す NaN。
    Signaling,
}

/// 読んだオペランド。有限なら値は `significand` × 2^`exponent` で、他の種類の `significand` は 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Operand {
    kind: Kind,
    bits: u64,
    value: Value,
}

/// 正確な有限の値: ±`significand` × 2^`exponent`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Value {
    negative: bool,
    exponent: i32,
    significand: u128,
}

impl Operand {
    /// NaN か。
    ///
    /// # 契約
    /// - 後: 静かな NaN か信号を出す NaN なら `true` @test(special_values_follow_the_rules_of_arm)
    const fn is_nan(&self) -> bool {
        matches!(self.kind, Kind::Quiet | Kind::Signaling)
    }

    /// 無限大か。
    ///
    /// # 契約
    /// - 後: 無限大なら `true` @test(special_values_follow_the_rules_of_arm)
    const fn is_infinite(&self) -> bool {
        matches!(self.kind, Kind::Infinity)
    }

    /// 0 か。
    ///
    /// # 契約
    /// - 後: 0 なら `true` @test(special_values_follow_the_rules_of_arm)
    const fn is_zero(&self) -> bool {
        matches!(self.kind, Kind::Zero)
    }
}

/// 形式 `precision` のビット `bits` を読む。半精度は形式の変換だけが読む。
///
/// # 契約
/// - 後: 種類と正確な値。FZ なら単精度と倍精度の非正規化数は 0 で、IDC が積もる @test(special_values_follow_the_rules_of_arm)
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> Operand)]
const fn unpack(precision: Precision, bits: u64, env: &mut Env) -> Operand {
    let fraction = precision.fraction();
    let negative = bits & precision.sign() != 0;
    let field = bits.wrapping_shr(fraction) & precision.top();
    let mantissa = bits & ones(fraction);
    let half = matches!(precision, Precision::Half);
    let lowest = 1i32.wrapping_sub(precision.bias()).wrapping_sub(fraction.cast_signed());
    let (kind, exponent, significand) = if field == 0 {
        if mantissa == 0 {
            (Kind::Zero, lowest, 0)
        } else if env.control.flush && !half {
            env.status.raise(Status::DENORMAL);
            (Kind::Zero, lowest, 0)
        } else {
            (Kind::Finite, lowest, mantissa)
        }
    } else if field == precision.top() && !(half && env.control.alternative_half) {
        if mantissa == 0 {
            (Kind::Infinity, 0, 0)
        } else if mantissa & precision.quiet() != 0 {
            (Kind::Quiet, 0, 0)
        } else {
            (Kind::Signaling, 0, 0)
        }
    } else {
        let exponent = lowest.wrapping_add(low32(field).cast_signed()).wrapping_sub(1);
        (Kind::Finite, exponent, mantissa | 1u64.wrapping_shl(fraction))
    };
    Operand { kind, bits, value: Value { negative, exponent, significand: wide128(significand) } }
}

/// オペランドのどれかが NaN なら、その答え。
///
/// # 契約
/// - 拒む: NaN が無ければ `None`
/// - 後: 信号を出す NaN のうち最初のもの、無ければ最初の静かな NaN を静かにしたもの (DN なら既定の NaN)。信号を出す NaN なら IOC が積もる @test(special_values_follow_the_rules_of_arm)
#[flux_rs::spec(fn(Precision, &[Operand], &mut Env) -> Option<u64>)]
fn nans(precision: Precision, operands: &[Operand], env: &mut Env) -> Option<u64> {
    let signaling = operands.iter().find(|operand| operand.kind == Kind::Signaling);
    if signaling.is_some() {
        env.status.raise(Status::INVALID);
    }
    let chosen = signaling.or_else(|| operands.iter().find(|operand| operand.kind == Kind::Quiet))?;
    Some(if env.control.default_nan { precision.default_nan() } else { chosen.bits | precision.quiet() })
}

/// 二つのオペランドを読む。
///
/// # 契約
/// - 拒む: どちらかが NaN なら、答えの NaN
/// - 後: NaN でない二つの値 @test(special_values_follow_the_rules_of_arm)
/// - 失敗: 変えうる env — 答えが NaN に決まっただけで、信号を出す NaN の IOC は積もる
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> Result<(Operand, Operand), u64>)]
fn numbers(precision: Precision, a: u64, b: u64, env: &mut Env) -> Result<(Operand, Operand), u64> {
    let (x, y) = (unpack(precision, a, env), unpack(precision, b, env));
    match nans(precision, &[x, y], env) {
        Some(answer) => Err(answer),
        None => Ok((x, y)),
    }
}

/// 0 が同じ 0 になる演算の、オペランドを読む。
///
/// # 契約
/// - 拒む: NaN か 0 なら、答えの NaN か同じ符号の 0
/// - 後: NaN でも 0 でもない値 @test(special_values_follow_the_rules_of_arm)
/// - 失敗: 変えうる env — 答えが決まっただけで、信号を出す NaN の IOC と、0 とみなした非正規化数の IDC は積もる
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> Result<Operand, u64>)]
fn nonzero(precision: Precision, bits: u64, env: &mut Env) -> Result<Operand, u64> {
    let x = unpack(precision, bits, env);
    match nans(precision, &[x], env) {
        Some(nan) => Err(nan),
        None if x.is_zero() => Err(precision.zero(x.value.negative)),
        None => Ok(x),
    }
}

/// 無効な演算の答え。
///
/// # 契約
/// - 後: 既定の NaN。IOC が積もる @test(special_values_follow_the_rules_of_arm)
#[flux_rs::spec(fn(Precision, &mut Env) -> u64)]
const fn invalid(precision: Precision, env: &mut Env) -> u64 {
    env.status.raise(Status::INVALID);
    precision.default_nan()
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
