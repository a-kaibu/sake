//! 加減乗除と平方根。

use sake_isa::Operands;
use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::f80::{Exceptions, Rounding};
use super::{Ieee, Mode, Operand, Size, finish, indefinite, infinity, pair, unpack, with_denormals};

/// `a + b` (`subtract` なら `a - b`)。
///
/// # 契約
/// - 後: 和 (差) を正しく丸めた値と例外 (SSE の ADDSS・ADDSD・SUBSS・SUBSD と同じ)。∞ - ∞ は不定値と無効な演算、ちょうど 0 になる和は最も近い値・正・0 の方向の丸めで +0、負の方向で -0 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn add(size: Size, Operands { a, b }: Operands<u64>, subtract: bool, mode: Mode) -> Ieee {
    pair(size, a, b, mode, subtract, |format, x, y| match (x.operand, y.operand) {
        (Operand::Infinity, Operand::Infinity) if x.negative != y.negative => Ieee::exact(indefinite(format), Exceptions::INVALID),
        (Operand::Infinity, _) => Ieee::exact(infinity(format, x.negative), Exceptions::NONE),
        (_, Operand::Infinity) => Ieee::exact(infinity(format, y.negative), Exceptions::NONE),
        (Operand::Zero, Operand::Zero) => {
            let negative = if x.negative == y.negative { x.negative } else { mode.rounding == Rounding::Down };
            Ieee::exact(if negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE)
        }
        (Operand::Zero, Operand::Finite(exponent, sig)) => finish(format, mode, y.negative, exponent, u128::from(sig) << 64),
        (Operand::Finite(exponent, sig), Operand::Zero) => finish(format, mode, x.negative, exponent, u128::from(sig) << 64),
        (Operand::Finite(ea, sa), Operand::Finite(eb, sb)) => {
            // 絶対値の大きい方を一つ目にする。
            let ((ea, sa, na), (eb, sb, nb)) = if (ea, sa) >= (eb, sb) { ((ea, sa, x.negative), (eb, sb, y.negative)) } else { ((eb, sb, y.negative), (ea, sa, x.negative)) };
            // 整数ビットを 125 番目に置き (繰り上がりの 2 ビットを空ける)、小さい方を揃えて外へ出たビットを寄せる。
            let big = u128::from(sa) << 62;
            let gap = u32::clamped(ea.saturating_sub(eb));
            let small = jam128(u128::from(sb) << 62, gap);
            let sum = if na == nb { big.saturating_add(small) } else { big.saturating_sub(small) };
            let down = mode.rounding == Rounding::Down;
            if sum == 0 {
                Ieee::exact(if down { 1u64 << format.sign } else { 0 }, Exceptions::NONE)
            } else {
                // sum / 2^125 × 2^ea = (sum / 2^127) × 2^(ea + 2)
                finish(format, mode, na, ea.saturating_add(2), sum)
            }
        }
        (Operand::Nan(_), _) | (_, Operand::Nan(_)) => Ieee::exact(indefinite(format), Exceptions::INVALID),
    })
}

/// `value >> count` で、外へ出たビットを最下位へ寄せる (128 ビット)。
pub(super) const fn jam128(value: u128, count: u32) -> u128 {
    if count == 0 {
        value
    } else if count < 128 {
        (value >> count) | if value << (128 - count) != 0 { 1 } else { 0 }
    } else if value != 0 {
        1
    } else {
        0
    }
}

/// `a × b`。
///
/// # 契約
/// - 後: 積を正しく丸めた値と例外 (SSE の MULSS・MULSD と同じ)。0 × ∞ は不定値と無効な演算 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn mul(size: Size, Operands { a, b }: Operands<u64>, mode: Mode) -> Ieee {
    pair(size, a, b, mode, false, |format, x, y| {
        let negative = x.negative != y.negative;
        match (x.operand, y.operand) {
            (Operand::Infinity, Operand::Zero) | (Operand::Zero, Operand::Infinity) => Ieee::exact(indefinite(format), Exceptions::INVALID),
            (Operand::Infinity, _) | (_, Operand::Infinity) => Ieee::exact(infinity(format, negative), Exceptions::NONE),
            (Operand::Zero, _) | (_, Operand::Zero) => Ieee::exact(if negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE),
            // (sa / 2^63)(sb / 2^63) = product / 2^126 = (product / 2^127) × 2
            (Operand::Finite(ea, sa), Operand::Finite(eb, sb)) => finish(format, mode, negative, ea.saturating_add(eb).saturating_add(1), u128::from(sa).wrapping_mul(u128::from(sb))),
            (Operand::Nan(_), _) | (_, Operand::Nan(_)) => Ieee::exact(indefinite(format), Exceptions::INVALID),
        }
    })
}

/// `a ÷ b`。
///
/// # 契約
/// - 後: 商を正しく丸めた値と例外 (SSE の DIVSS・DIVSD と同じ)。0 ÷ 0 と ∞ ÷ ∞ は不定値と無効な演算、0 でない有限の値 ÷ 0 は ∞ と 0 による除算 @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn div(size: Size, Operands { a, b }: Operands<u64>, mode: Mode) -> Ieee {
    pair(size, a, b, mode, false, |format, x, y| {
        let negative = x.negative != y.negative;
        match (x.operand, y.operand) {
            (Operand::Infinity, Operand::Infinity) | (Operand::Zero, Operand::Zero) => Ieee::exact(indefinite(format), Exceptions::INVALID),
            (Operand::Infinity, _) => Ieee::exact(infinity(format, negative), Exceptions::NONE),
            (_, Operand::Infinity) | (Operand::Zero, _) => Ieee::exact(if negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE),
            (Operand::Finite(..), Operand::Zero) => Ieee::exact(infinity(format, negative), Exceptions::ZERO_DIVIDE),
            (Operand::Finite(ea, sa), Operand::Finite(eb, sb)) => {
                // (sa × 2^64) ÷ sb は 2^63 より大きく 2^65 より小さい。商 / 2^64 × 2^(ea - eb) = (商 / 2^127) × 2^(ea - eb + 63)
                let dividend = u128::from(sa) << 64;
                let divisor = u128::from(sb);
                let quotient = dividend.checked_div(divisor).absent(Absent::DividedByZero, 0);
                let rest = dividend.checked_rem(divisor).absent(Absent::DividedByZero, 0);
                // 商を左へ寄せてから、余りがあれば最下位を立てる (寄せた商の下のビットは 0)。
                let shift = quotient.leading_zeros().saturating_sub(1);
                let sig = (quotient << (shift & 127)) | u128::from(rest != 0);
                let exponent = ea.saturating_sub(eb).saturating_add(63).saturating_sub(i32::clamped(shift));
                finish(format, mode, negative, exponent, sig)
            }
            (Operand::Nan(_), _) | (_, Operand::Nan(_)) => Ieee::exact(indefinite(format), Exceptions::INVALID),
        }
    })
}

/// `a` の平方根。
///
/// # 契約
/// - 後: 平方根を正しく丸めた値と例外 (SSE の SQRTSS・SQRTSD と同じ)。-0 は -0、負の値 (0 を除く) は不定値と無効な演算、NaN は静かにして返す (信号を出す NaN なら無効な演算) @test(ieee_arithmetic_matches_the_reference_cases)
#[must_use]
pub fn sqrt(size: Size, a: u64, mode: Mode) -> Ieee {
    let format = size.format();
    let x = unpack(format, a, mode.daz);
    let raised = if x.denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
    let result = match x.operand {
        Operand::Nan(signaling) => return Ieee::exact(a | format.quiet, if signaling { Exceptions::INVALID } else { Exceptions::NONE }),
        Operand::Zero => Ieee::exact(if x.negative { 1u64 << format.sign } else { 0 }, Exceptions::NONE),
        Operand::Infinity | Operand::Finite(..) if x.negative => Ieee::exact(indefinite(format), Exceptions::INVALID),
        Operand::Infinity => Ieee::exact(infinity(format, false), Exceptions::NONE),
        Operand::Finite(exponent, sig) => {
            // 値 = sig × 2^(exponent - 63)。指数が奇数なら仮数を 2 倍して指数を偶数にし、平方根の 63 ビット以上が
            // 整数として出るよう 2^62 (か 2^63) を掛ける: n = sig × 2^k、値 = n × 2^(exponent - 63 - k)、
            // exponent - 63 - k は偶数。
            let k: u32 = if exponent & 1 == 0 { 63 } else { 64 };
            let n = u128::from(sig) << k;
            let root = n.isqrt();
            let inexact = root.wrapping_mul(root) != n;
            // 値の平方根 = root × 2^((exponent - 63 - k) / 2) = (root / 2^127) × 2^((exponent - 63 - k) / 2 + 127)
            let half = ((crate::i32_to_i64(exponent) - 63 - crate::i32_to_i64(crate::count_to_i32(k))) / 2).wrapping_add(127);
            // 根の下に不正確のビットを足す (根を 64 ビット上げたので下位の 64 ビットは空き)。
            let sig = (root << 64).wrapping_add(u128::from(inexact));
            finish(format, mode, false, i32::clamped(half.wrapping_sub(64)), sig)
        }
    };
    with_denormals(result, raised)
}
