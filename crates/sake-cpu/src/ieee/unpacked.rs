//! ほどいた値と、特別な値の扱いと、結果の組み立て。

use sake_num::Clamped;
use crate::f80::Exceptions;
use super::{Format, Ieee, Mode, Size, round_to};

/// 読んだオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operand {
    /// NaN (信号を出す NaN か)。
    Nan(bool),
    /// 無限大。
    Infinity,
    /// 0 (DAZ で 0 として読んだ非正規化数を含む)。
    Zero,
    /// 0 でない有限の値: 仮数 (ビット 63 が整数ビット) / 2^63 × 2^指数。
    Finite(i32, u64),
}

/// 読んだオペランドと符号と、非正規化数を読んだか (DE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Unpacked {
    /// 負。
    pub(super) negative: bool,
    /// 値。
    pub(super) operand: Operand,
    /// 非正規化数を値として読んだ (DAZ のときは 0 として読むので立たない)。
    pub(super) denormal: bool,
}

/// 形式 `format` のビット `bits` を読む。
///
/// # 契約
/// - 後: 符号と値の種類と値 (有限なら正規化した仮数と偏らない指数)、非正規化数を値として読んだか。DAZ なら非正規化数は同じ符号の 0 @test(ieee_arithmetic_matches_the_reference_cases)
pub(super) fn unpack(format: &Format, bits: u64, daz: bool) -> Unpacked {
    let negative = (bits >> format.sign) & 1 != 0;
    let field = (bits >> format.fraction) & format.top;
    let mantissa = bits & format.mantissa;
    let plain = |operand| Unpacked { negative, operand, denormal: false };
    if field == format.top {
        return plain(if mantissa == 0 { Operand::Infinity } else { Operand::Nan(mantissa & format.quiet == 0) });
    }
    if field == 0 {
        if mantissa == 0 || daz {
            return plain(Operand::Zero);
        }
        let shift = mantissa.leading_zeros();
        let exponent = 63i32.wrapping_sub(crate::count_to_i32(shift)).wrapping_add(1).wrapping_sub(format.bias).wrapping_sub(i32::clamped(format.fraction));
        return Unpacked { negative, operand: Operand::Finite(exponent, mantissa << (shift & 63)), denormal: true };
    }
    let exponent = i32::clamped(field).wrapping_sub(format.bias);
    plain(Operand::Finite(exponent, (1u64 << 63) | (mantissa << format.widen)))
}

/// 形式 `format` の不定値 (負の静かな NaN)。
///
/// # 契約
/// - 後: 符号が 1、指数が全て 1、仮数が静かな NaN の印だけのビット @test(ieee_arithmetic_matches_the_reference_cases)
pub(super) const fn indefinite(format: &Format) -> u64 {
    (1u64 << format.sign) | (format.top << format.fraction) | format.quiet
}

/// 形式 `format` の、符号 `negative` の無限大。
pub(super) const fn infinity(format: &Format, negative: bool) -> u64 {
    (if negative { 1u64 << format.sign } else { 0 }) | (format.top << format.fraction)
}

/// 符号 `negative` の有限の値 `significand` (128 ビット、0 でない) / 2^127 × 2^`exponent` を形式 `format` へ丸め、
/// FTZ を当てる。
///
/// # 契約
/// - 前: `significand` は 0 でない @caller
/// - 後: 値を正しく丸めたビットと例外と小ささ。FTZ (mode.flush) で小さすぎれば同じ符号の 0 と、下位桁あふれと不正確 @test(ieee_arithmetic_matches_the_reference_cases)
pub(super) fn finish(format: &Format, mode: Mode, negative: bool, exponent: i32, significand: u128) -> Ieee {
    let shift = significand.leading_zeros();
    let normal = significand << (shift & 127);
    let high = u64::clamped(normal >> 64);
    let low = u64::clamped(normal & u128::from(u64::MAX));
    let sig = high | u64::from(low != 0);
    let field = exponent.saturating_sub(i32::clamped(shift)).saturating_add(format.bias);
    let packed = round_to(format, negative, field, sig, mode.rounding);
    // 精度の下のビット (整数ビットの下の format.fraction ビットより下)。
    let rounded = sig & format.beyond != 0;
    if mode.flush && packed.tiny {
        let sign = if negative { 1u64 << format.sign } else { 0 };
        return Ieee { bits: sign, raised: Exceptions::UNDERFLOW.with(Exceptions::PRECISION), tiny: true, rounded };
    }
    Ieee { bits: packed.bits, raised: packed.raised, tiny: packed.tiny, rounded }
}

/// 二つのオペランドのどちらかが NaN なら、SSE の規則の結果 (一つ目が NaN ならそれを、そうでなければ二つ目を
/// 静かにした値。どちらかが信号を出す NaN なら無効な演算)。
///
/// # 契約
/// - 拒む: どちらも NaN でなければ `None`
/// - 後: 一つ目が NaN なら一つ目、そうでなければ二つ目を静かにしたビットと、信号を出す NaN があれば無効な演算 @test(ieee_arithmetic_matches_the_reference_cases)
pub(super) const fn nans(format: &Format, a: u64, x: Unpacked, b: u64, y: Unpacked) -> Option<Ieee> {
    let signaling = matches!(x.operand, Operand::Nan(true)) || matches!(y.operand, Operand::Nan(true));
    let raised = if signaling { Exceptions::INVALID } else { Exceptions::NONE };
    match (x.operand, y.operand) {
        (Operand::Nan(_), _) => Some(Ieee::exact(a | format.quiet, raised)),
        (_, Operand::Nan(_)) => Some(Ieee::exact(b | format.quiet, raised)),
        (Operand::Infinity | Operand::Zero | Operand::Finite(..), Operand::Infinity | Operand::Zero | Operand::Finite(..)) => None,
    }
}

/// 二つのオペランドのどちらかを非正規化数として読んだら DE。
pub(super) const fn denormals(x: Unpacked, y: Unpacked) -> Exceptions {
    if x.denormal || y.denormal { Exceptions::DENORMAL } else { Exceptions::NONE }
}

/// 二つのオペランドの演算の共通の形: 読み、NaN を SSE の規則で返し、`body` が値を決め、非正規化数を読んだら DE を
/// 足す (無効な演算と 0 による除算は DE を伴わない。実 CPU で確かめた)。`flip` なら二つ目の符号を変えて読む。
///
/// # 契約
/// - 後: どちらかが NaN なら [`nans`] の結果、そうでなければ `body` の結果に、無効な演算・0 による除算でなく非正規化数を読んでいれば DE を足したもの @test(ieee_arithmetic_matches_the_reference_cases)
pub(super) fn pair<F: FnOnce(&Format, Unpacked, Unpacked) -> Ieee>(size: Size, a: u64, b: u64, mode: Mode, flip: bool, body: F) -> Ieee {
    let format = size.format();
    let x = unpack(format, a, mode.daz);
    let mut y = unpack(format, b, mode.daz);
    if let Some(nan) = nans(format, a, x, b, y) {
        return nan;
    }
    if flip {
        y.negative = !y.negative;
    }
    with_denormals(body(format, x, y), denormals(x, y))
}

/// 結果に DE を足す (無効な演算と 0 による除算なら足さない)。
pub(super) const fn with_denormals(result: Ieee, denormal: Exceptions) -> Ieee {
    if result.raised.contains(Exceptions::INVALID) || result.raised.contains(Exceptions::ZERO_DIVIDE) {
        result
    } else {
        Ieee { raised: result.raised.with(denormal), ..result }
    }
}
