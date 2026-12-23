//! GDI+ と Direct2D の単精度の数。
//!
//! どちらも (x86 では) SSE の単精度で計算し、NaN の内容もそのまま行列や点に残る。Rust の `f32` の四則は NaN の内容を決めないので、
//! ビットのままの型 [`Real`] に包み、NaN になった答えを SSE の規則で決め直す。NaN でない答えは IEEE で一つに決まる。
//! 数はこの型でだけ計算する (`f32` のまま四則をしない) ことで、どのホストでも Windows と同じビットになる。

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
pub(in crate::win) const RADIANS: Real = Real(0x3c8e_fa35);
/// FSIN の範囲 (2^63 未満) の外の角を先に割る数: 64 ビットの仮数の π に 2^62 を掛けた数。
const FAR_TURNS: F80 = F80 { significand: 0xc90f_daa2_2168_c235, sign_exponent: 0x403e };

impl Real {
    /// 0。
    pub(in crate::win) const ZERO: Real = Real(0);
    /// 1。
    pub(in crate::win) const ONE: Real = Real(0x3f80_0000);
    /// 0.5。
    pub(in crate::win) const HALF: Real = Real(0x3f00_0000);

    /// 定数 `value` の数。
    ///
    /// # 契約
    /// - 後: `value` のビット列の数
    #[flux_rs::spec(fn(f32) -> Real)]
    pub(in crate::win) const fn of(value: f32) -> Real {
        Real(value.to_bits())
    }

    /// ビット列から。
    ///
    /// # 契約
    /// - 後: `bits` をビット列とする数
    ///
    /// 篩型で絞らない: 数のビット列はどの値でも
    #[flux_rs::spec(fn(u32) -> Real)]
    pub(in crate::win) const fn from_bits(bits: u32) -> Real {
        Real(bits)
    }

    /// ビット列。
    ///
    /// # 契約
    /// - 後: [`Real::from_bits`] に渡せば同じ数になるビット列
    ///
    /// 篩型で絞らない: 数のビット列はどの値でも
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win) const fn bits(self) -> u32 {
        self.0
    }

    /// 符号つき整数から (CVTSI2SS)。
    ///
    /// # 契約
    /// - 後: `value` に最も近い単精度の数 (同じ近さなら偶数) @test(real_arithmetic_matches_the_cpu)
    ///
    /// 篩型で絞らない: 整数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(i32) -> Real)]
    pub(in crate::win) fn from_int(value: i32) -> Real {
        single(ieee::from_int(Size::Single, i64::from(value), Mode::NEAREST).bits)
    }

    /// 0.5 を足して負の無限大の方向へ丸めた整数 (INT の点の関数の丸め)。
    ///
    /// # 契約
    /// - 後: 単精度で 0.5 を足した数を負の無限大の方向へ丸めた整数。NaN か 32 ビットに入らなければ 0x80000000 @test(the_rules_match_the_windows_grid)
    ///
    /// 篩型で絞らない: 整数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(in crate::win) fn to_int(self) -> u32 {
        (self + Real::HALF).floored().cast_unsigned()
    }

    /// 負の無限大の方向へ丸めた整数。
    ///
    /// # 契約
    /// - 後: `self` 以下の最大の整数。NaN か 32 ビットに入らなければ -2^31 @test(the_rules_match_the_windows_grid)
    ///
    /// 篩型で絞らない: 整数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(Self) -> i32)]
    pub(in crate::win) fn floored(self) -> i32 {
        let down = Mode { rounding: Rounding::Down, ..Mode::NEAREST };
        low32(ieee::to_int(Size::Single, u64::from(self.0), down, false, IntWidth::Dword).0).cast_signed()
    }

    /// 最も近い整数 (CVTPS2DQ、同じ近さなら偶数)。
    ///
    /// # 契約
    /// - 後: 最も近い整数。NaN か 32 ビットに入らなければ -2^31 @kani(real_nearest) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (変換するだけ)
    #[flux_rs::spec(fn(Self) -> i32)]
    pub(in crate::win) fn nearest(self) -> i32 {
        low32(ieee::to_int(Size::Single, u64::from(self.0), Mode::NEAREST, false, IntWidth::Dword).0).cast_signed()
    }

    /// 0 の方向へ丸めた整数 (CVTTSS2SI) を、また単精度にした数。
    ///
    /// # 契約
    /// - 後: INT に入らない数と NaN は -2^31 @test(sake::guests gdipline::the_default_host_matches_windows)
    pub(in crate::win) fn through_int(self) -> Real {
        Real::from_int(low32(ieee::to_int(Size::Single, u64::from(self.0), Mode::NEAREST, true, IntWidth::Dword).0).cast_signed())
    }

    /// `other` との小さい方 (MINSS)。
    ///
    /// # 契約
    /// - 後: `self` が `other` より小さければ `self`、他 (等しいか、どちらかが NaN) は `other` @test(sake::guests gdipline::the_default_host_matches_windows)
    pub(in crate::win) const fn smaller(self, other: Real) -> Real {
        if self.below(other) { self } else { other }
    }

    /// `other` との大きい方 (MAXSS)。
    ///
    /// # 契約
    /// - 後: `other` が `self` より小さければ `self`、他 (等しいか、どちらかが NaN) は `other` @test(sake::guests gdippgrad::the_default_host_matches_windows)
    pub(in crate::win) const fn larger(self, other: Real) -> Real {
        if other.below(self) { self } else { other }
    }

    /// 絶対値。
    ///
    /// # 契約
    /// - 後: 符号のビットを 0 にした数
    pub(in crate::win) const fn abs(self) -> Real {
        Real(self.0 & !SIGN)
    }

    /// `other` より小さいか。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @test(the_rules_match_the_windows_grid)
    pub(in crate::win) const fn below(self, other: Real) -> bool {
        f32::from_bits(self.0) < f32::from_bits(other.0)
    }

    /// 数として等しいか。
    ///
    /// # 契約
    /// - 後: 0 と -0 は等しく、NaN は何とも等しくない @test(the_rules_match_the_windows_grid)
    pub(in crate::win) const fn equals(self, other: Real) -> bool {
        f32::from_bits(self.0) == f32::from_bits(other.0)
    }

    /// `other` 以下か。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @test(sake::guests gdippath::the_default_host_matches_windows)
    pub(in crate::win) const fn at_most(self, other: Real) -> bool {
        f32::from_bits(self.0) <= f32::from_bits(other.0)
    }

    /// 符号を変えた数。
    ///
    /// # 契約
    /// - 後: 符号のビットだけが違う数 (NaN でも)
    pub(in crate::win) const fn minus(self) -> Real {
        Real(self.0 ^ SIGN)
    }

    /// 有限か。
    ///
    /// # 契約
    /// - 後: NaN でも無限大でもなければ真
    pub(in crate::win) const fn is_finite(self) -> bool {
        f32::from_bits(self.0).is_finite()
    }

    /// 0 か (符号によらない)。
    ///
    /// # 契約
    /// - 後: 0 か -0 なら真 @kani(real_classes)
    pub(in crate::win) const fn is_zero(self) -> bool {
        self.0 & !SIGN == 0
    }

    /// `by` を掛けて `more` を足した数。積は丸めない (FMA)。
    ///
    /// # 契約
    /// - 後: 正確な積と和を、最も近い数へ一度だけ丸めた数 @test(products_and_sums_are_rounded_once)
    pub(in crate::win) fn times_plus(self, by: Real, more: Real) -> Real {
        Real::of(libm::fmaf(f32::from_bits(self.0), f32::from_bits(by.0), f32::from_bits(more.0)))
    }

    /// 平方根 (SQRTSS)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた平方根。NaN は静かにした数、負は不定値 @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests gdipdraw::the_default_host_matches_windows)
    pub(in crate::win) fn root(self) -> Real {
        single(ieee::sqrt(Size::Single, u64::from(self.0), Mode::NEAREST).bits)
    }

    /// `by` で割った余り (fmodf)。
    ///
    /// # 契約
    /// - 後: 0 へ切り捨てた商の余り (正確な値、符号は `self` のもの。`self` が -0 なら 0)。`self` が有限でなければ [`Real::unsettled`] の数 @test(sake::guests d2dmath::the_default_host_matches_windows)
    pub(in crate::win) fn remainder(self, by: Real) -> Real {
        if self.is_zero() {
            return Real::ZERO;
        }
        self.unsettled().unwrap_or_else(|| Real::of(libm::fmodf(f32::from_bits(self.0), f32::from_bits(by.0))))
    }

    /// 有限でない数を割った余り。
    ///
    /// # 契約
    /// - 拒む: 有限なら `None` (値は計算して決まる)
    /// - 後: NaN は静かにした数、無限大は不定値 @kani(real_classes)
    /// - 失敗: 何も変えない
    const fn unsettled(self) -> Option<Real> {
        if self.is_finite() {
            None
        } else if f32::from_bits(self.0).is_nan() {
            Some(Real(self.0 | QUIET))
        } else {
            Some(INDEFINITE)
        }
    }

    /// `exponent` 乗。倍精度で計算して丸める。
    ///
    /// # 契約
    /// - 後: `self` の `exponent` 乗に最も近い数 @test(sake::guests d2dmath::the_default_host_matches_windows) @test(sake::guests gdipgrad::the_default_host_matches_windows)
    pub(in crate::win) fn power(self, exponent: Real) -> Real {
        Double::of(self).power(Double::of(exponent)).real()
    }

    /// 三角関数を計算せずに決まる、弧度の角 `self` の (正弦と正接, 余弦)。
    ///
    /// # 契約
    /// - 拒む: 有限で 0 でなければ `None` (値は計算して決まる)
    /// - 後: 有限でなければどちらも [`Real::unsettled`] の数、0 は同じ符号の 0 と 1 @kani(real_plain_angles)
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(Self) -> Option<(Real, Real)>)]
    const fn plain_angle(self) -> Option<(Real, Real)> {
        match self.unsettled() {
            Some(answer) => Some((answer, answer)),
            None if self.is_zero() => Some((self, Real::ONE)),
            None => None,
        }
    }

    /// 弧度で表した角 `self` の、x87 の三角関数の命令 `function` の二つの答え (FSINCOS は sin と cos、FPTAN は tan と 1)。
    ///
    /// 倍精度を経て単精度に丸める。命令の範囲 (2^63 未満) の外の角は、先に π × 2^62 で割った余り (FPREM1) にする。
    ///
    /// # 契約
    /// - 後: [`Real::plain_angle`] の角はその答え、他は命令の答え @kani(real_plain_angles) @test(the_rules_match_the_windows_grid) @test(sake::guests d2dmath::the_default_host_matches_windows) @test(huge_angles_come_into_range)
    pub(in crate::win) fn trig(self, function: Function) -> (Real, Real) {
        if let Some(answer) = self.plain_angle() {
            return answer;
        }
        let mut angle = F80::from_f32_bits(self.0).value;
        loop {
            match angle.trig(function, Rounding::Nearest) {
                Trig::Values(first, second) => return (narrow(first.value), narrow(second.value)),
                Trig::OutOfRange => angle = angle.remainder(FAR_TURNS, true).value.value,
            }
        }
    }

    /// 度で表した角 `self` の (sin, cos)。弧度に直す積は単精度。
    ///
    /// # 契約
    /// - 後: 無限大と NaN は sin も cos も NaN、他はその角の (sin, cos) @test(the_rules_match_the_windows_grid)
    pub(in crate::win) fn sin_cos_degrees(self) -> (Real, Real) {
        (self * RADIANS).trig(Function::SinCos)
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

pub(in crate::win) use self::double::{Double, bell, displayed, heading, light, shown};
