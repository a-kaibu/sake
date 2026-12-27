//! 単精度の値の演算。

use std::ops::{Add, Div, Mul, Neg, Sub};
use sake_cpu::f80::{F80, Rounding};
use sake_cpu::ieee::{self, Mode, Size};
use super::{INDEFINITE, QUIET, Real};

/// ieee の単精度の答え (下位 32 ビット)。
pub(super) const fn single(bits: u64) -> Real {
    let [a, b, c, d, ..] = bits.to_le_bytes();
    Real(u32::from_le_bytes([a, b, c, d]))
}

/// x87 の数を倍精度に丸め、続けて単精度に丸めた数。
///
/// # 契約
/// - 後: 二度丸めた数。NaN は静かな NaN @test(the_rules_match_the_windows_grid)
pub(super) fn narrow(value: F80) -> Real {
    let double = value.to_f64_bits(Rounding::Nearest).0;
    single(ieee::convert(Size::Double, Size::Single, double, Mode::NEAREST).bits)
}

/// 二つの数 `a`・`b` の四則の答え `result` の、NaN の内容を SSE の規則で決める。
///
/// # 契約
/// - 後: NaN でなければ `result`、NaN なら初めの NaN のオペランドを静かにした数、どちらも NaN でなければ不定値 0xffc00000 @test(real_arithmetic_matches_the_cpu) @kani(gdiplus_nan_operands)
pub(super) const fn settle(a: Real, b: Real, result: f32) -> Real {
    if !result.is_nan() {
        Real(result.to_bits())
    } else if f32::from_bits(a.0).is_nan() {
        Real(a.0 | QUIET)
    } else if f32::from_bits(b.0).is_nan() {
        Real(b.0 | QUIET)
    } else {
        INDEFINITE
    }
}

impl Add for Real {
    type Output = Real;
    fn add(self, other: Real) -> Real {
        settle(self, other, f32::from_bits(self.0) + f32::from_bits(other.0))
    }
}

impl Sub for Real {
    type Output = Real;
    fn sub(self, other: Real) -> Real {
        settle(self, other, f32::from_bits(self.0) - f32::from_bits(other.0))
    }
}

impl Mul for Real {
    type Output = Real;
    fn mul(self, other: Real) -> Real {
        settle(self, other, f32::from_bits(self.0) * f32::from_bits(other.0))
    }
}

impl Div for Real {
    type Output = Real;
    fn div(self, other: Real) -> Real {
        settle(self, other, f32::from_bits(self.0) / f32::from_bits(other.0))
    }
}

impl Neg for Real {
    type Output = Real;
    fn neg(self) -> Real {
        self.minus()
    }
}
