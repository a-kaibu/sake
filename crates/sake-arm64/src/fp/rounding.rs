//! 正確な値を、形式の精度へ一度だけ丸める。

use super::*;

/// 仮数 `significand` の下位 `drop` ビットを丸めて落とす。
///
/// # 契約
/// - 後: 丸めた整数と、割り切れなかったか @test(integers_round_in_every_direction)
pub(super) const fn drop_bits(significand: u128, drop: u32, rounding: Rounding, negative: bool) -> (u128, bool) {
    let kept = significand.unbounded_shr(drop);
    let rest = match u128::MAX.checked_shl(drop) {
        Some(above) => significand & !above,
        None => significand,
    };
    // 落とすビットの最上位と、それより下。
    let (half, below) = match drop.checked_sub(1) {
        Some(top) => match 1u128.checked_shl(top) {
            Some(bit) => (rest & bit != 0, rest & !bit != 0),
            None => (false, rest != 0),
        },
        None => (false, false),
    };
    let inexact = half || below;
    let up = match rounding {
        Rounding::Nearest => half && (below || kept & 1 == 1),
        Rounding::Away => half,
        Rounding::Up => inexact && !negative,
        Rounding::Down => inexact && negative,
        Rounding::Zero => false,
        Rounding::Odd => inexact && kept & 1 == 0,
    };
    (if up { kept.wrapping_add(1) } else { kept }, inexact)
}

/// 0 でない正確な値を形式 `precision` へ丸める。
///
/// # 契約
/// - 前: `value.significand` は 0 でない @caller
/// - 後: 正しく丸めた値のビット。上位桁あふれ・下位桁あふれ・不正確が積もる。FZ なら、丸める前に小さすぎる単精度と倍精度は 0 @test(arithmetic_matches_the_host)
#[flux_rs::spec(fn(Precision, Value, Rounding, &mut Env) -> u64)]
pub(super) const fn round(precision: Precision, value: Value, rounding: Rounding, env: &mut Env) -> u64 {
    let Value { negative, exponent, significand } = value;
    let sign = precision.zero(negative);
    let fraction = precision.fraction();
    let half = matches!(precision, Precision::Half);
    let lead = significand.leading_zeros();
    // 最上位のビットの重みと、正規化数の最小の指数。
    let weight = exponent.wrapping_add(127).wrapping_sub(lead.cast_signed());
    let least = 1i32.wrapping_sub(precision.bias());
    if weight < least && env.control.flush && !half {
        env.status.raise(Status::UNDERFLOW);
        return sign;
    }
    let short = if weight < least { least.wrapping_sub(weight).cast_unsigned() } else { 0 };
    let drop = 127u32.wrapping_sub(fraction).wrapping_add(short);
    let (kept, inexact) = drop_bits(significand.wrapping_shl(lead), drop, rounding, negative);
    if short != 0 && inexact {
        env.status.raise(Status::UNDERFLOW);
    }
    // 正規化数の仮数の最上位のビットが、指数の欄に 1 を足す。
    let field = if weight < least { 0 } else { wide(weight.wrapping_sub(least).cast_unsigned()) };
    let packed = field.wrapping_shl(fraction).wrapping_add(low64(kept));
    let reached = packed.wrapping_shr(fraction);
    if half && env.control.alternative_half {
        if reached > precision.top() {
            env.status.raise(Status::INVALID);
            return sign | 0x7FFF;
        }
    } else if reached >= precision.top() {
        env.status.raise(Status::OVERFLOW);
        env.status.raise(Status::INEXACT);
        return overflowed(precision, negative, rounding);
    }
    if inexact {
        env.status.raise(Status::INEXACT);
    }
    sign | packed
}

/// 大きすぎる値の答え。
///
/// # 契約
/// - 後: 丸め方が 0 から遠ざかる向きなら無限大、でなければ最大の有限の値 @test(overflow_follows_the_direction)
pub(super) const fn overflowed(precision: Precision, negative: bool, rounding: Rounding) -> u64 {
    let infinite = match rounding {
        Rounding::Nearest | Rounding::Away => true,
        Rounding::Up => !negative,
        Rounding::Down => negative,
        Rounding::Zero | Rounding::Odd => false,
    };
    let infinity = precision.infinity(negative);
    if infinite { infinity } else { infinity.wrapping_sub(1) }
}
