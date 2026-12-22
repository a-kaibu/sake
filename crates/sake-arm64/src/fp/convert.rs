//! 形式の変換: 精度・整数・固定小数点。

use super::{Env, Kind, Precision, Rounding, Status, Value, drop_bits, nans, nonzero, round, unpack};
use crate::bits::{low64, ones, sign_extend, wide128};
use crate::state::Size;

/// 固定小数点の形: 幅・符号・小数点より下のビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed {
    /// 幅。
    pub size: Size,
    /// 符号つきか。
    pub signed: bool,
    /// 小数点より下のビット数 (0 から 64)。
    pub fraction: u32,
}

/// 形式 `from` の値を形式 `to` へ変える。
///
/// # 契約
/// - 後: 丸め方 `rounding` で正しく丸めた値。NaN は仮数の上のビットを残して静かにする @test(conversions_match_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, Precision, u64, Rounding, &mut Env) -> u64)]
pub fn convert(from: Precision, to: Precision, bits: u64, rounding: Rounding, env: &mut Env) -> u64 {
    let x = unpack(from, bits, env);
    let negative = x.value.negative;
    // 無限大と NaN の無い半精度。
    let finite_only = to == Precision::Half && env.control.alternative_half;
    match x.kind {
        Kind::Quiet | Kind::Signaling if finite_only => {
            env.status.raise(Status::INVALID);
            to.zero(negative)
        }
        Kind::Quiet | Kind::Signaling => match nans(from, &[x], env) {
            Some(_) if env.control.default_nan => to.default_nan(),
            _ => {
                let payload = (bits & ones(from.fraction())).wrapping_shl(64u32.wrapping_sub(from.fraction()));
                to.infinity(negative) | to.quiet() | payload.wrapping_shr(64u32.wrapping_sub(to.fraction()))
            }
        },
        Kind::Infinity if finite_only => {
            env.status.raise(Status::INVALID);
            to.zero(negative) | 0x7FFF
        }
        Kind::Infinity => to.infinity(negative),
        Kind::Zero => to.zero(negative),
        Kind::Finite => round(to, x.value, rounding, env),
    }
}

/// 浮動小数点の形のまま、整数の値へ丸める。
///
/// # 契約
/// - 後: 丸め方 `rounding` の整数の値 (0 になれば元の符号の 0)。`exact` なら、変わったとき IXC が積もる @test(integers_round_in_every_direction)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, Rounding, bool, &mut Env) -> u64)]
pub fn round_to_integral(precision: Precision, bits: u64, rounding: Rounding, exact: bool, env: &mut Env) -> u64 {
    let x = match nonzero(precision, bits, env) {
        Ok(x) => x,
        Err(answer) => return answer,
    };
    let Value { negative, exponent, significand } = x.value;
    if x.is_infinite() || exponent >= 0 {
        return bits;
    }
    let (kept, inexact) = drop_bits(significand, exponent.unsigned_abs(), rounding, negative);
    if exact && inexact {
        env.status.raise(Status::INEXACT);
    }
    if kept == 0 {
        return precision.zero(negative);
    }
    round(precision, Value { negative, exponent: 0, significand: kept }, Rounding::Zero, env)
}

/// 固定小数点へ変える。
///
/// # 契約
/// - 後: 丸め方 `rounding` の値 (幅の外のビットは 0)。入らなければ端の値、NaN なら 0 で、どちらも IOC だけが積もる @test(conversions_match_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, Fixed, Rounding, &mut Env) -> u64)]
pub fn to_fixed(precision: Precision, bits: u64, to: Fixed, rounding: Rounding, env: &mut Env) -> u64 {
    let x = unpack(precision, bits, env);
    let Value { negative, exponent, significand } = x.value;
    if x.is_nan() {
        env.status.raise(Status::INVALID);
        return 0;
    }
    let exponent = exponent.wrapping_add(to.fraction.cast_signed());
    let (magnitude, inexact) = if x.is_infinite() || (exponent > 64 && significand != 0) {
        (u128::MAX, false)
    } else if exponent >= 0 {
        (significand.wrapping_shl(exponent.cast_unsigned()), false)
    } else {
        drop_bits(significand, exponent.unsigned_abs(), rounding, negative)
    };
    // 符号ごとの、絶対値の上限。
    let limit = match (to.signed, negative) {
        (true, true) => wide128(to.size.sign()),
        (true, false) => wide128(to.size.sign().wrapping_sub(1)),
        (false, true) => 0,
        (false, false) => wide128(to.size.cut(u64::MAX)),
    };
    if magnitude > limit {
        env.status.raise(Status::INVALID);
    } else if inexact {
        env.status.raise(Status::INEXACT);
    }
    let magnitude = low64(magnitude.min(limit));
    to.size.cut(if negative { magnitude.wrapping_neg() } else { magnitude })
}

/// 固定小数点の値 `value` を浮動小数点へ変える。
///
/// # 契約
/// - 後: FPCR の丸め方で正しく丸めた値。0 は +0 @test(conversions_match_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, Fixed, &mut Env) -> u64)]
pub const fn from_fixed(precision: Precision, value: u64, from: Fixed, env: &mut Env) -> u64 {
    let value = if from.signed { sign_extend(value, from.size.bits()) } else { from.size.cut(value) };
    if value == 0 {
        return precision.zero(false);
    }
    let negative = from.signed && value.cast_signed() < 0;
    let significand = wide128(if negative { value.wrapping_neg() } else { value });
    round(precision, Value { negative, exponent: from.fraction.cast_signed().wrapping_neg(), significand }, env.control.rounding, env)
}
