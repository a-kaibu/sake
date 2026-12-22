//! GDI+ の単精度の数 (REAL)。
//!
//! GDI+ (x86) は SSE の単精度で計算し、NaN の内容もそのまま行列や点に残る。Rust の `f32` の四則は NaN の内容を決めないので、
//! ビットのままの型 [`Real`] に包み、NaN になった答えを SSE の規則で決め直す。NaN でない答えは IEEE で一つに決まる。
//! GDI+ の数はこの型でだけ計算する (`f32` のまま四則をしない) ことで、どのホストでも Windows と同じビットになる。

use std::ops::{Add, Div, Mul, Neg, Sub};

use sake_cpu::alu::low32;
use sake_cpu::f80::{F80, Function, Rounding, Trig};
use sake_cpu::ieee::{self, IntWidth, Mode, Size};

use crate::win::ctx::FromArg;

/// 単精度の数のビット列。`==` はビットの一致 (数としての一致は [`Real::equals`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Real(u32);

/// SSE の不定値 (無効な演算の答え)。
const INDEFINITE: Real = Real(0xffc0_0000);
/// NaN の静かな印。
const QUIET: u32 = 0x0040_0000;
/// 符号のビット。
const SIGN: u32 = 0x8000_0000;

/// 度を弧度にする係数 (単精度の π/180)。
const RADIANS: Real = Real(0x3c8e_fa35);
/// FSIN の範囲 (2^63 未満) の外の角を先に割る数: 64 ビットの仮数の π に 2^62 を掛けた数。
const FAR_TURNS: F80 = F80 { significand: 0xc90f_daa2_2168_c235, sign_exponent: 0x403e };

impl Real {
    /// 0。
    pub(super) const ZERO: Real = Real(0);
    /// 1。
    pub(super) const ONE: Real = Real(0x3f80_0000);
    /// 0.5。
    pub(super) const HALF: Real = Real(0x3f00_0000);

    /// ビット列から。
    ///
    /// # 契約
    /// - 後: `bits` をビット列とする数
    ///
    /// 篩型で絞らない: 数のビット列はどの値でも
    #[flux_rs::spec(fn(u32) -> Real)]
    pub(super) const fn from_bits(bits: u32) -> Real {
        Real(bits)
    }

    /// ビット列。
    ///
    /// # 契約
    /// - 後: [`Real::from_bits`] に渡せば同じ数になるビット列
    ///
    /// 篩型で絞らない: 数のビット列はどの値でも
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn bits(self) -> u32 {
        self.0
    }

    /// 符号つき整数から (CVTSI2SS)。
    ///
    /// # 契約
    /// - 後: `value` に最も近い単精度の数 (同じ近さなら偶数) @test(real_arithmetic_matches_the_cpu)
    ///
    /// 篩型で絞らない: 整数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(i32) -> Real)]
    pub(super) fn from_int(value: i32) -> Real {
        single(ieee::from_int(Size::Single, i64::from(value), Mode::NEAREST).bits)
    }

    /// 0.5 を足して負の無限大の方向へ丸めた整数 (INT の点の関数の丸め)。
    ///
    /// # 契約
    /// - 後: 単精度で 0.5 を足した数を負の無限大の方向へ丸めた整数。NaN か 32 ビットに入らなければ 0x80000000 @test(the_rules_match_the_windows_grid)
    ///
    /// 篩型で絞らない: 整数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) fn to_int(self) -> u32 {
        (self + Real::HALF).floored().cast_unsigned()
    }

    /// 負の無限大の方向へ丸めた整数。
    ///
    /// # 契約
    /// - 後: `self` 以下の最大の整数。NaN か 32 ビットに入らなければ -2^31 @test(the_rules_match_the_windows_grid)
    ///
    /// 篩型で絞らない: 整数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(Self) -> i32)]
    pub(super) fn floored(self) -> i32 {
        let down = Mode { rounding: Rounding::Down, ..Mode::NEAREST };
        low32(ieee::to_int(Size::Single, u64::from(self.0), down, false, IntWidth::Dword).0).cast_signed()
    }

    /// 0 の方向へ丸めた整数 (CVTTSS2SI) を、また単精度にした数。
    ///
    /// # 契約
    /// - 後: INT に入らない数と NaN は -2^31 @test(sake::guests gdipline::the_default_host_matches_windows)
    pub(super) fn through_int(self) -> Real {
        Real::from_int(low32(ieee::to_int(Size::Single, u64::from(self.0), Mode::NEAREST, true, IntWidth::Dword).0).cast_signed())
    }

    /// `other` との小さい方 (MINSS)。
    ///
    /// # 契約
    /// - 後: `self` が `other` より小さければ `self`、他 (等しいか、どちらかが NaN) は `other` @test(sake::guests gdipline::the_default_host_matches_windows)
    pub(super) const fn smaller(self, other: Real) -> Real {
        if self.below(other) { self } else { other }
    }

    /// `other` との大きい方 (MAXSS)。
    ///
    /// # 契約
    /// - 後: `other` が `self` より小さければ `self`、他 (等しいか、どちらかが NaN) は `other` @test(sake::guests gdippgrad::the_default_host_matches_windows)
    pub(super) const fn larger(self, other: Real) -> Real {
        if other.below(self) { self } else { other }
    }

    /// 平方根 (SQRTSS)。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の数。負の数は不定値、NaN は静かな NaN @test(sake::guests gdipdraw::the_default_host_matches_windows)
    pub(super) fn root(self) -> Real {
        single(ieee::sqrt(Size::Single, u64::from(self.0), Mode::NEAREST).bits)
    }

    /// 絶対値。
    ///
    /// # 契約
    /// - 後: 符号のビットを 0 にした数
    pub(super) const fn abs(self) -> Real {
        Real(self.0 & !SIGN)
    }

    /// `other` より小さいか。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @test(the_rules_match_the_windows_grid)
    pub(super) const fn below(self, other: Real) -> bool {
        f32::from_bits(self.0) < f32::from_bits(other.0)
    }

    /// 数として等しいか。
    ///
    /// # 契約
    /// - 後: 0 と -0 は等しく、NaN は何とも等しくない @test(the_rules_match_the_windows_grid)
    pub(super) const fn equals(self, other: Real) -> bool {
        f32::from_bits(self.0) == f32::from_bits(other.0)
    }

    /// `other` 以下か。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @test(sake::guests gdippath::the_default_host_matches_windows)
    pub(super) const fn at_most(self, other: Real) -> bool {
        f32::from_bits(self.0) <= f32::from_bits(other.0)
    }

    /// 符号を変えた数。
    ///
    /// # 契約
    /// - 後: 符号のビットだけが違う数 (NaN でも)
    pub(super) const fn minus(self) -> Real {
        Real(self.0 ^ SIGN)
    }

    /// 有限か。
    ///
    /// # 契約
    /// - 後: NaN でも無限大でもなければ真
    pub(super) const fn is_finite(self) -> bool {
        f32::from_bits(self.0).is_finite()
    }

    /// 度で表した角 `self` の (sin, cos)。
    ///
    /// 弧度に直す積は単精度、sin と cos は x87 の FSINCOS で、倍精度を経て単精度に丸める。FSINCOS の範囲 (2^63 未満) の外の角は、
    /// 先に π × 2^62 で割った余り (FPREM1) にする。
    ///
    /// # 契約
    /// - 後: 無限大と NaN は sin も cos も NaN、他はその角の (sin, cos) @test(the_rules_match_the_windows_grid)
    pub(super) fn sin_cos_degrees(self) -> (Real, Real) {
        let mut angle = F80::from_f32_bits((self * RADIANS).0).value;
        loop {
            match angle.trig(Function::SinCos, Rounding::Nearest) {
                Trig::Values(sin, cos) => return (narrow(sin.value), narrow(cos.value)),
                Trig::OutOfRange => angle = angle.remainder(FAR_TURNS, true).value.value,
            }
        }
    }
}

/// ieee の単精度の答え (下位 32 ビット)。
///
/// # 契約
/// - 後: `bits` の下位 32 ビットをビット列とする数
///
/// 篩型で絞らない: 数のビット列はどの値でも
#[flux_rs::spec(fn(u64) -> Real)]
const fn single(bits: u64) -> Real {
    let [a, b, c, d, ..] = bits.to_le_bytes();
    Real(u32::from_le_bytes([a, b, c, d]))
}

/// x87 の数を倍精度に丸め、続けて単精度に丸めた数。
///
/// # 契約
/// - 後: 二度丸めた数。NaN は静かな NaN @test(the_rules_match_the_windows_grid)
fn narrow(value: F80) -> Real {
    let double = value.to_f64_bits(Rounding::Nearest).0;
    single(ieee::convert(Size::Double, Size::Single, double, Mode::NEAREST).bits)
}

/// 二つの数 `a`・`b` の四則の答え `result` の、NaN の内容を SSE の規則で決める。
///
/// # 契約
/// - 後: NaN でなければ `result`、NaN なら初めの NaN のオペランドを静かにした数、どちらも NaN でなければ不定値 0xffc00000 @test(real_arithmetic_matches_the_cpu) @kani(gdiplus_nan_operands)
const fn settle(a: Real, b: Real, result: f32) -> Real {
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

impl FromArg for Real {
    ///
    /// 篩型で絞らない: 数のビット列はどの値でも
    #[flux_rs::spec(fn(u32) -> Self)]
    fn from_arg(raw: u32) -> Real {
        Real(raw)
    }
}

mod double;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub(super) use self::double::{Double, bell, heading, light, raised, shown};
