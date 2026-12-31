//! GDI+ が途中の計算に使う倍精度の数と、倍精度で計算した釣鐘の形。
//!
//! 線のグラデーションの行列は、角の sin と cos から三点を倍精度で作り、単精度に丸める。四則は SSE2 の命令の実装 (sake-cpu の ieee) に
//! 任せるので、NaN の内容まで同じになる。

use sake_cpu::Operands;
use std::ops::{Add, Div, Mul, Neg, Sub};

use sake_cpu::f80::{F80, Function, Rounding, Trig};
use sake_cpu::ieee::{self, Mode, Size};

use super::{FAR_TURNS, Real, single};

#[cfg(kani)]
mod proofs;

/// 倍精度の数のビット列。`==` はビットの一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Double(u64);

/// 符号のビット。
const SIGN: u64 = 0x8000_0000_0000_0000;
/// 円周率に最も近い数。
const PI: Double = Double(0x4009_21fb_5444_2d18);
/// 180。
const HALF_TURN: Double = Double(0x4066_8000_0000_0000);
/// sin と cos を x87 で計算し始める角の大きさ。1.2e3 から 2.6e10 までの弧度は [`Real`] の角から作れないので、その間のどこでも同じ答えになる。
const FAR: f64 = 65_536.0;

impl Double {
    /// 0。
    pub const ZERO: Double = Double(0);
    /// 1。
    pub const ONE: Double = Double(0x3ff0_0000_0000_0000);

    /// ビット列 `bits` の数。
    #[must_use]
    pub const fn from_bits(bits: u64) -> Double {
        Double(bits)
    }

    /// 倍精度の定数 `value`。
    #[must_use]
    pub const fn exact(value: f64) -> Double {
        Double(value.to_bits())
    }

    /// 符号を除いた数。
    ///
    /// # 契約
    /// - 後: 符号のビットを消した数 @kani(double_orders)
    #[must_use]
    pub const fn abs(self) -> Double {
        Double(self.0 & !SIGN)
    }

    /// `other` より小さいか。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @kani(double_orders)
    #[must_use]
    pub const fn below(self, other: Double) -> bool {
        f64::from_bits(self.0) < f64::from_bits(other.0)
    }

    /// `other` 以下か。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @kani(double_orders)
    #[must_use]
    pub const fn at_most(self, other: Double) -> bool {
        f64::from_bits(self.0) <= f64::from_bits(other.0)
    }

    /// `other` と同じ値か (0 は符号によらない)。
    ///
    /// # 契約
    /// - 後: どちらかが NaN なら偽 @kani(double_orders)
    #[must_use]
    pub const fn equals(self, other: Double) -> bool {
        self.at_most(other) && other.at_most(self)
    }

    /// 有限か。
    ///
    /// # 契約
    /// - 後: 無限大でも NaN でもなければ真 @kani(double_orders)
    #[must_use]
    pub const fn is_finite(self) -> bool {
        f64::from_bits(self.0).is_finite()
    }

    /// `other` との大きい方 (MAXSD)。
    ///
    /// # 契約
    /// - 後: `other` より大きければ自身、他は `other` @kani(double_orders)
    #[must_use]
    pub const fn larger(self, other: Double) -> Double {
        if other.below(self) { self } else { other }
    }

    /// `other` との小さい方 (MINSD)。
    ///
    /// # 契約
    /// - 後: `other` より小さければ自身、他は `other` @kani(double_orders)
    #[must_use]
    pub const fn smaller(self, other: Double) -> Double {
        if self.below(other) { self } else { other }
    }

    /// 平方根 (SQRTSD)。
    ///
    /// # 契約
    /// - 後: 最も近い値へ丸めた平方根。負は不定値 @test(double_arithmetic_matches_the_host)
    #[must_use]
    pub fn root(self) -> Double {
        Double(ieee::sqrt(Size::Double, self.0, Mode::NEAREST).bits)
    }

    /// 自身以下の最大の整数の数。
    ///
    /// # 契約
    /// - 後: 切り下げた数 @test(double_arithmetic_matches_the_host)
    #[must_use]
    pub fn floored(self) -> Double {
        Double(libm::floor(f64::from_bits(self.0)).to_bits())
    }

    /// 単精度の数を倍精度にした数 (CVTSS2SD)。
    ///
    /// # 契約
    /// - 後: 同じ値の数。NaN は静かにして上の桁へ寄せる @test(double_arithmetic_matches_the_host)
    #[must_use]
    pub fn of(value: Real) -> Double {
        Double(ieee::convert(Size::Single, Size::Double, u64::from(value.0), Mode::NEAREST).bits)
    }

    /// 単精度に丸めた数 (CVTSD2SS)。
    ///
    /// # 契約
    /// - 後: 最も近い単精度の数 (同じ近さなら偶数)。NaN は静かな NaN @test(double_arithmetic_matches_the_host)
    #[must_use]
    pub fn real(self) -> Real {
        single(ieee::convert(Size::Double, Size::Single, self.0, Mode::NEAREST).bits)
    }

    /// `exponent` 乗。
    ///
    /// # 契約
    /// - 後: `self` の `exponent` 乗を倍精度に丸めた数 @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[must_use]
    pub fn power(self, exponent: Double) -> Double {
        Double(libm::pow(f64::from_bits(self.0), f64::from_bits(exponent.0)).to_bits())
    }

    /// 弧度で表した小さい角の (sin, cos)。
    ///
    /// # 契約
    /// - 後: 倍精度の sin と cos @proptest(sake_vector::real::tests::an_angle_points_back)
    #[must_use]
    pub fn sin_cos(self) -> (Double, Double) {
        let radians = f64::from_bits(self.0);
        (Double(libm::sin(radians).to_bits()), Double(libm::cos(radians).to_bits()))
    }

    /// 度で表した角 `degrees` の (sin, cos)。弧度へは倍精度の π を掛けて 180 で割る。
    ///
    /// Windows は小さい角を正しく丸め、大きい角を x87 の FSINCOS (66 ビットの π) で計算する。FSINCOS の範囲の外は [`Real::sin_cos_degrees`] と
    /// 同じく先に割る。
    ///
    /// # 契約
    /// - 後: その角の (sin, cos)。無限大はどちらも NaN @test(sake::guests gdipline::the_default_host_matches_windows)
    #[must_use]
    pub fn sin_cos_degrees(degrees: Real) -> (Double, Double) {
        let radians = Double::of(degrees) * PI / HALF_TURN;
        let near = f64::from_bits(radians.0);
        if near.abs() < FAR {
            return (Double(libm::sin(near).to_bits()), Double(libm::cos(near).to_bits()));
        }
        let mut angle = F80::from_f64_bits(radians.0).value;
        loop {
            match angle.trig(Function::SinCos, Rounding::Nearest) {
                Trig::Values(sin, cos) => return (from_x87(sin.value), from_x87(cos.value)),
                Trig::OutOfRange => angle = angle.remainder(FAR_TURNS, true).value.value,
            }
        }
    }
}

/// 向き (`across`, `down`) の、横軸からの角 (弧度)。
///
/// # 契約
/// - 後: x87 の atan2(`down`, `across`) を単精度へ 0 の方向に丸めた数 (実機の GDI+ の弧の角)。範囲は -π から π @proptest(sake_vector::real::tests::an_angle_points_back)
#[must_use]
pub fn bearing(across: Double, down: Double) -> Real {
    single(u64::from(F80::from_f64_bits(across.0).value.atan2(F80::from_f64_bits(down.0).value, Rounding::Nearest).value.to_f32_bits(Rounding::Zero).0))
}

/// x87 の数を倍精度に丸めた数。
///
/// # 契約
/// - 後: 最も近い倍精度の数 (同じ近さなら偶数) @test(sake::guests gdipline::the_default_host_matches_windows)
fn from_x87(value: F80) -> Double {
    Double(value.to_f64_bits(Rounding::Nearest).0)
}

/// 向き (`across`, `down`) の、横軸からの角 (度)。
///
/// # 契約
/// - 後: atan2(`down`, `across`) に 180 を掛けて倍精度の π で割り、単精度に丸めた数。範囲は -180 から 180 @test(sake::guests gdipline::the_default_host_matches_windows)
#[must_use]
pub fn heading(across: Real, down: Real) -> Real {
    let wide = |value: Real| F80::from_f32_bits(value.0).value;
    let angle = wide(across).atan2(wide(down), Rounding::Nearest).value;
    (from_x87(angle) * HALF_TURN / PI).real()
}

/// 明るさ `value` (0 から 255) の光の強さ (0 から 255)。
///
/// # 契約
/// - 後: 255 に対する割合を 2.2 乗した強さ @test(sake::guests gdipgrad::the_default_host_matches_windows)
#[must_use]
pub fn light(value: u8) -> Real {
    Double((255.0 * libm::pow(f64::from(value) / 255.0, 2.2)).to_bits()).real()
}

/// 1023 段の光の強さ `step` の明るさ (0 から 255)。
///
/// # 契約
/// - 後: 1023 に対する割合の 2.2 乗根を四捨五入した明るさ。1023 からは 255 @test(sake::guests gdipgrad::the_default_host_matches_windows)
#[must_use]
pub fn shown(step: u16) -> u8 {
    let bright = Double((255.0 * libm::pow(f64::from(step) / 1023.0, 1.0 / 2.2)).to_bits()).real();
    let [low, ..] = bright.to_int().min(255).to_le_bytes();
    low
}

/// 3354 段の光の強さ `step` の、sRGB の明るさ (0 から 255)。Direct2D が色を混ぜた光の強さを画素に戻す表。
///
/// # 契約
/// - 後: 3354 に対する割合を sRGB の曲線 (0.0031308 までは 12.92 倍、上は 2.4 乗根の 1.055 倍から 0.055 を引いた数) で明るさにして四捨五入した数。3354 からは 255 @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[must_use]
pub fn displayed(step: u16) -> u8 {
    let share = f64::from(step.min(3354)) / 3354.0;
    let bright = if share < 0.003_130_8 { 12.92 * share } else { 1.055 * libm::pow(share, 1.0 / 2.4) - 0.055 };
    let [low, ..] = Double((255.0 * bright).to_bits()).real().to_int().min(255).to_le_bytes();
    low
}

/// 釣鐘の片側の、0 から 255 までの `step` 番目の高さ (0 から 1)。
///
/// 正規分布を -2σ から 2σ まで積んだ量を 0 から 1 に伸ばし、65536 分の 1 の単位にした表。前の半分は切り捨て、後の半分は前の半分を裏返す。
///
/// # 契約
/// - 後: 0 で 0、255 で 1、`step` と 255 - `step` の和は 1 @test(sake::guests gdipblend::the_default_host_matches_windows)
#[must_use]
pub fn bell(step: u8) -> Real {
    let edge = libm::erf(core::f64::consts::SQRT_2);
    let sum = |step: u8| {
        let spread = core::f64::consts::SQRT_2 * (2.0 * f64::from(step) / 255.0 - 1.0);
        libm::floor((libm::erf(spread) + edge) / (2.0 * edge) * 65_536.0) / 65_536.0
    };
    let height = if step < 128 { sum(step) } else { 1.0 - sum(255_u8.saturating_sub(step)) };
    Double(height.to_bits()).real()
}

impl Add for Double {
    type Output = Double;
    fn add(self, other: Double) -> Double {
        Double(ieee::add(Size::Double, Operands { a: self.0, b: other.0 }, false, Mode::NEAREST).bits)
    }
}

impl Sub for Double {
    type Output = Double;
    fn sub(self, other: Double) -> Double {
        Double(ieee::add(Size::Double, Operands { a: self.0, b: other.0 }, true, Mode::NEAREST).bits)
    }
}

impl Mul for Double {
    type Output = Double;
    fn mul(self, other: Double) -> Double {
        Double(ieee::mul(Size::Double, Operands { a: self.0, b: other.0 }, Mode::NEAREST).bits)
    }
}

impl Div for Double {
    type Output = Double;
    fn div(self, other: Double) -> Double {
        Double(ieee::div(Size::Double, Operands { a: self.0, b: other.0 }, Mode::NEAREST).bits)
    }
}

impl Neg for Double {
    type Output = Double;
    fn neg(self) -> Double {
        Double(self.0 ^ SIGN)
    }
}
