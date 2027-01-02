//! 比較、最小と最大、幅と整数の間の変換。

use sake_isa::{Fraction, Operands, QuietNan};
use core::cmp::Ordering;
use sake_num::Clamped;
use crate::f80::{Exceptions, Rounding, shift_round};
use super::{Format, Ieee, Mode, Operand, Size, Unpacked, denormals, finish, unpack};

/// DAZ を当てたビット (非正規化数を同じ符号の 0 にする)。
///
/// # 契約
/// - 後: `daz` で `bits` が非正規化数なら同じ符号の 0、それ以外は `bits` @test(ieee_arithmetic_matches_the_reference_cases)
pub(super) const fn zeroed(format: &Format, bits: u64, daz: bool) -> u64 {
    if daz && (bits >> format.fraction) & format.top == 0 { bits & (1u64 << format.sign) } else { bits }
}

/// 二つの値の比較 (COMISS・UCOMISS・CMPSS の述語の元)。`signaling` なら静かな NaN でも無効な演算。
///
/// # 契約
/// - 後: 順序 (どちらかが NaN なら `None`、+0 と -0 は等しい) と例外 (信号を出す NaN か、`signaling` で NaN があれば無効な演算。NaN が無く非正規化数を読めば DE) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn compare(size: Size, Operands { a, b }: Operands<u64>, quiet: QuietNan, Mode { daz, .. }: Mode) -> (Option<Ordering>, Exceptions) {
    let format = size.format();
    let x = unpack(format, a, daz);
    let y = unpack(format, b, daz);
    let nan = |operand: Operand| match operand {
        Operand::Nan(signal) => Some(signal),
        Operand::Infinity | Operand::Zero | Operand::Finite(..) => None,
    };
    match (nan(x.operand), nan(y.operand)) {
        (None, None) => {}
        (first, second) => {
            let invalid = quiet.raises() || first == Some(true) || second == Some(true);
            return (None, if invalid { Exceptions::INVALID } else { Exceptions::NONE });
        }
    }
    let key = |value: Unpacked| -> (i8, i32, u64) {
        match value.operand {
            Operand::Infinity => (if value.negative { -2 } else { 2 }, 0, 0),
            Operand::Finite(exponent, sig) => (if value.negative { -1 } else { 1 }, exponent, sig),
            Operand::Zero | Operand::Nan(_) => (0, 0, 0),
        }
    };
    let (sx, ex, mx) = key(x);
    let (sy, ey, my) = key(y);
    // 符号の違う値・無限大・0 は種類の順で決まり、同じ符号の有限の値は絶対値 (指数、仮数) の順 (負なら逆)。
    let order = if sx != sy {
        sx.cmp(&sy)
    } else if sx > 0 {
        (ex, mx).cmp(&(ey, my))
    } else {
        (ey, my).cmp(&(ex, mx))
    };
    (Some(order), denormals(x, y))
}

/// MINSS・MAXSS (`max` なら大きい方)。どちらかが NaN か、どちらも 0 なら二つ目をそのまま返す。
///
/// # 契約
/// - 後: 小さい方 (`max` なら大きい方) のビット (DAZ を当てた後)。どちらかが NaN か、どちらも 0 (符号によらず) なら二つ目。NaN があれば無効な演算、NaN が無く非正規化数を読めば DE @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn min_max(size: Size, Operands { a, b }: Operands<u64>, max: bool, mode: Mode) -> Ieee {
    let format = size.format();
    let (order, raised) = compare(size, Operands { a, b }, QuietNan::Raises, mode);
    let (a, b) = (zeroed(format, a, mode.daz), zeroed(format, b, mode.daz));
    let first = match order {
        Some(Ordering::Less) => !max,
        Some(Ordering::Greater) => max,
        Some(Ordering::Equal) | None => false,
    };
    Ieee::exact(if first { a } else { b }, raised)
}

/// 大きさ `from` の値を大きさ `to` へ (CVTSS2SD・CVTSD2SS)。
///
/// # 契約
/// - 後: 値を `to` へ正しく丸めた値と例外。NaN は静かにして内容の上位のビットを残す (信号を出す NaN なら無効な演算) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn convert(from: Size, to: Size, bits: u64, mode: Mode) -> Ieee {
    let source = from.format();
    let target = to.format();
    let x = unpack(source, bits, mode.daz);
    let sign = if x.negative { 1u64 << target.sign } else { 0 };
    let raised = if x.denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
    let result = match x.operand {
        Operand::Nan(signaling) => {
            let payload = bits & source.mantissa;
            let payload = if target.fraction >= source.fraction { payload << (target.fraction - source.fraction) } else { payload >> (source.fraction - target.fraction) };
            return Ieee::exact(sign | (target.top << target.fraction) | target.quiet | payload, if signaling { Exceptions::INVALID } else { Exceptions::NONE });
        }
        Operand::Infinity => Ieee::exact(sign | (target.top << target.fraction), Exceptions::NONE),
        Operand::Zero => Ieee::exact(sign, Exceptions::NONE),
        Operand::Finite(exponent, sig) => finish(target, mode, x.negative, exponent, u128::from(sig) << 64),
    };
    Ieee { raised: result.raised.with(raised), ..result }
}

/// 同じ大きさのまま、方向 `rounding` で整数の値へ丸める (ROUNDSS・ROUNDSD の一つの欄)。
///
/// # 契約
/// - 後: 整数の値 (符号は元のまま) と例外 (値が変われば PE)。無限大と整数の値はそのまま、NaN は静かにする (信号を出す NaN なら無効な演算)。DAZ なら非正規化数は同じ符号の 0 @test(random_instructions_match_the_cpu) @test(rounding_to_integral_values_matches_the_host)
#[must_use]
pub fn integral(size: Size, bits: u64, rounding: Rounding, daz: bool) -> Ieee {
    let format = size.format();
    let x = unpack(format, bits, daz);
    let sign = bits & (1u64 << format.sign);
    match x.operand {
        Operand::Nan(signaling) => Ieee::exact(bits | format.quiet, if signaling { Exceptions::INVALID } else { Exceptions::NONE }),
        Operand::Infinity => Ieee::exact(bits, Exceptions::NONE),
        Operand::Zero => Ieee::exact(sign, Exceptions::NONE),
        Operand::Finite(exponent, significand) => {
            if exponent >= i32::clamped(format.fraction) {
                return Ieee::exact(bits, Exceptions::NONE);
            }
            // 値 = significand × 2^(exponent - 63): 整数の部分は significand >> (63 - exponent)。
            let shift = u32::clamped(63i64 - crate::i32_to_i64(exponent));
            let (magnitude, inexact, _) = shift_round(significand, shift, rounding, x.negative);
            let raised = if inexact { Exceptions::PRECISION } else { Exceptions::NONE };
            if magnitude == 0 {
                return Ieee::exact(sign, raised);
            }
            // 整数は仮数の桁に収まるので、この丸めは値を変えない。
            let whole = finish(format, Mode::NEAREST, x.negative, 127, u128::from(magnitude));
            Ieee::exact(whole.bits, raised)
        }
    }
}

/// 符号つき整数から (CVTSI2SS・CVTSI2SD)。
///
/// # 契約
/// - 後: `value` を大きさ `size` へ正しく丸めた値と例外 (0 は +0) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn from_int(size: Size, value: i64, mode: Mode) -> Ieee {
    let format = size.format();
    if value == 0 {
        return Ieee::exact(0, Exceptions::NONE);
    }
    // |value| / 2^127 × 2^127
    finish(format, mode, value < 0, 127, u128::from(value.unsigned_abs()))
}

/// 変換先の符号つきの整数の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntWidth {
    /// 32 ビット。
    Dword,
    /// 64 ビット。
    Qword,
}

/// 幅 `width` の符号つきの整数へ (CVTSS2SI・CVTSD2SI、`fraction` が `Cut` なら CVTTSS2SI・CVTTSD2SI)。
///
/// # 契約
/// - 後: 値を方向 (`fraction` が `Cut` なら 0 の方向) で整数へ丸めたビットと例外 (不正確なら PE)。NaN・∞・範囲の外は整数の不定値 (符号のビットだけが 1) と無効な演算。幅の上のビットは 0 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn to_int(size: Size, bits: u64, mode: Mode, fraction: Fraction, width: IntWidth) -> (u64, Exceptions) {
    // (値の最上位のビットの位置の上限、符号のビット、幅の全てのビット)
    let (top, sign, mask): (i32, u64, u64) = match width {
        IntWidth::Dword => (31, 0x8000_0000, 0xFFFF_FFFF),
        IntWidth::Qword => (63, 0x8000_0000_0000_0000, u64::MAX),
    };
    let indefinite = (sign, Exceptions::INVALID);
    let format = size.format();
    let x = unpack(format, bits, mode.daz);
    let rounding = if fraction == Fraction::Cut { Rounding::Zero } else { mode.rounding };
    match x.operand {
        Operand::Nan(_) | Operand::Infinity => indefinite,
        Operand::Zero => (0, Exceptions::NONE),
        Operand::Finite(exponent, sig) => {
            if exponent > top {
                return indefinite;
            }
            // 値 = sig × 2^(exponent - 63): 整数の部分は sig >> (63 - exponent)。
            let shift = u32::clamped(63i64 - crate::i32_to_i64(exponent));
            let (magnitude, inexact, _) = shift_round(sig, shift, rounding, x.negative);
            // 負の数だけが、絶対値で符号のビットと同じ大きさになれる。
            if magnitude > sign || (magnitude == sign && !x.negative) {
                return indefinite;
            }
            let value = if x.negative { 0u64.wrapping_sub(magnitude) } else { magnitude };
            (value & mask, if inexact { Exceptions::PRECISION } else { Exceptions::NONE })
        }
    }
}
