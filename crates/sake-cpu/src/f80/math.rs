//! 三角関数でない超越関数 (F2XM1・FYL2X・FYL2XP1・FPATAN)。
//!
//! どれも 128 ビットの仮数 ([`Wide`]) の級数で求めてから一度だけ丸める。log は x = 2^e × m (√½ ≤ m < √2) に
//! 分けて ln m = 2 atanh((m - 1)/(m + 1)) の級数、2^x - 1 は expm1(x ln 2) の級数、atan は π/6 を使う簡約の
//! 後の級数。結果は正しく丸めた値で、実機の x87 との差は最後のビットの一つ分まで (checks/x86-oracle が
//! 確かめる)。精度の制御は効かない (実機も効かない)。

use super::wide::Wide;
use super::{Class, Exceptions, F80, Precision, Rounded, Rounding, denormal_operands, nan_operands};

/// ln 2。
const LN2: Wide = Wide { negative: false, exponent: -1, mantissa: 0xB172_17F7_D1CF_79AB_C9E3_B398_03F2_F6AF };
/// log2 e。
const LOG2E: Wide = Wide { negative: false, exponent: 0, mantissa: 0xB8AA_3B29_5C17_F0BB_BE87_FED0_691D_3E88 };
/// π。
const PI: Wide = Wide { negative: false, exponent: 1, mantissa: 0xC90F_DAA2_2168_C234_C4C6_628B_80DC_1CD1 };
/// √3。
const SQRT3: Wide = Wide { negative: false, exponent: 0, mantissa: 0xDDB3_D742_C265_539D_92BA_16B8_3C5C_1DC4 };
/// √2 × 2^63 の整数部 (これより大きい仮数は m/2 にして簡約する)。
const SQRT2_SIGNIFICAND: u64 = 0xB504_F333_F9DE_6484;
/// 2 - √3 = tan(π/12) (これより大きい atan の引数は π/6 を使って簡約する)。
const TAN_PI_12: Wide = Wide { negative: false, exponent: -2, mantissa: 0x8930_A2F4_F66A_B189_B517_A51F_0E8F_88ED };

/// F2XM1・FYL2X・FYL2XP1・FPATAN の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Math {
    /// F2XM1: ST(0) = 2^ST(0) - 1。
    Exp2Minus1,
    /// FYL2X: ST(1) = ST(1) × log2 ST(0) で下ろす。
    Log2,
    /// FYL2XP1: ST(1) = ST(1) × log2 (ST(0) + 1) で下ろす。
    Log2Plus1,
    /// FPATAN: ST(1) = atan (ST(1) / ST(0)) (象限は二つの符号で決める) で下ろす。
    Atan,
}

/// 級数 `Σ first × ratio^k / divisor(k)` を、項が最初の項より 2^-140 小さくなるまで足す。
///
/// # 契約
/// - 前: |ratio| < 1 @caller
/// - 後: k = 0 からの項 `first × ratio^k ÷ divisor(k)` の和 (項が十分小さくなるか 200 項で打ち切る) @test(math_matches_the_host_libm_within_an_ulp)
///
/// 篩型で絞らない: 級数の和はビットの並びの浮動小数点の算術で、値は篩型に載らない
#[flux_rs::spec(fn(Wide, Wide, F) -> Wide)]
fn series<F: Fn(u64) -> u64>(first: Wide, ratio: Wide, divisor: F) -> Wide {
    let (mut sum, mut power) = (Wide::ZERO, first);
    for k in 0..200u64 {
        let term = power.div_small(divisor(k));
        if term.negligible(first.exponent) {
            break;
        }
        sum = sum.add(term);
        power = power.mul(ratio);
    }
    sum
}

/// 1 から 2 の間の仮数 `m` (√½ ≤ m < √2) の ln m。
///
/// # 契約
/// - 前: √½ ≤ m < √2 @caller
/// - 後: ln m = 2 atanh((m - 1)/(m + 1)) の級数の和。m = 1 なら 0 @test(math_matches_the_host_libm_within_an_ulp)
fn ln_near_one(m: Wide) -> Wide {
    ln_of_ratio(m.add(Wide::ONE.neg()), m.add(Wide::ONE))
}

/// ln (1 + u) = 2 atanh(u / (2 + u)) を、分子 `numerator` = u と分母 `denominator` = 2 + u から求める。
///
/// # 契約
/// - 前: |u / (2 + u)| ≤ 0.18 @caller
/// - 後: 2 × (s + s³/3 + s⁵/5 + …)、s = numerator / denominator @test(math_matches_the_host_libm_within_an_ulp)
fn ln_of_ratio(numerator: Wide, denominator: Wide) -> Wide {
    let s = numerator.div(denominator);
    if s.is_zero() {
        return Wide::ZERO;
    }
    let sum = series(s, s.mul(s), |k| 2u64.wrapping_mul(k).wrapping_add(1));
    Wide { exponent: sum.exponent.wrapping_add(1), ..sum }
}

/// 正の有限の値 `x` の log2 x。
///
/// # 契約
/// - 前: `x` は正の 0 でない有限の値 @caller
/// - 後: log2 x @test(math_matches_the_host_libm_within_an_ulp)
fn log2(x: F80) -> Wide {
    let (e, m) = split_sqrt2(Wide::from_f80(x));
    Wide::from_fixed(i128::from(e), 0).add(ln_near_one(m).mul(LOG2E))
}

/// 正の値 `w` を `m × 2^e` (√½ ≤ m < √2) に分ける (ln m の級数が速く収まる範囲)。
///
/// # 契約
/// - 前: `w` は正の 0 でない値 @caller
/// - 後: `m × 2^e` が `w` と等しく、m の仮数の上位 64 ビットが √2 × 2^63 の整数部以下なら m は [1, 2)、超えれば [½, 1) @test(split_values_land_between_the_square_roots_of_a_half_and_two)
///
/// 篩型で絞らない: 指数は値のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(Wide) -> (i32, Wide))]
fn split_sqrt2(w: Wide) -> (i32, Wide) {
    if w.mantissa >> 64 > u128::from(SQRT2_SIGNIFICAND) {
        (w.exponent.wrapping_add(1), Wide { exponent: -1, ..w })
    } else {
        (w.exponent, Wide { exponent: 0, ..w })
    }
}

/// -1 より大きい 0 でない有限の値 `x` の log2 (x + 1)。|x| < 1/4 なら x / (2 + x) の級数、他は x + 1 の log2。
///
/// # 契約
/// - 前: `x` は -1 より大きい 0 でない有限の値 @caller
/// - 後: log2 (x + 1) @test(math_matches_the_host_libm_within_an_ulp)
fn log2_plus_one(x: F80) -> Wide {
    let u = Wide::from_f80(x);
    let sum = u.add(Wide::ONE);
    if u.exponent < -2 {
        return ln_of_ratio(u, sum.add(Wide::ONE)).mul(LOG2E);
    }
    // |x| ≥ 1/4 なら x + 1 は 128 ビットの仮数に厳密に収まる。
    let (e, m) = split_sqrt2(sum);
    Wide::from_fixed(i128::from(e), 0).add(ln_near_one(m).mul(LOG2E))
}

/// log の値の種類と符号 (負か)。
#[derive(Clone, Copy)]
enum Log {
    /// ±∞。
    Infinite(bool),
    /// ±0。
    Zero(bool),
    /// 0 でない有限の値。
    Finite(bool),
}

/// |t| ≤ ln 2 程度の expm1 t = t + t²/2! + t³/3! + …。
///
/// # 契約
/// - 前: |t| ≤ 1 @caller
/// - 後: t^(k+1)/(k+1)! の和 @test(math_matches_the_host_libm_within_an_ulp)
fn expm1(t: Wide) -> Wide {
    let (mut sum, mut term) = (Wide::ZERO, t);
    for k in 1..200u64 {
        if term.negligible(t.exponent) {
            break;
        }
        sum = sum.add(term);
        term = term.mul(t).div_small(k.wrapping_add(1));
    }
    sum
}

/// 0 ≤ z ≤ 1 の atan z。
///
/// # 契約
/// - 前: 0 ≤ z ≤ 1 @caller
/// - 後: z > 2 - √3 なら π/6 + atan((z√3 - 1)/(z + √3))、他は z - z³/3 + z⁵/5 - … @test(math_matches_the_host_libm_within_an_ulp)
fn atan_unit(z: Wide) -> Wide {
    let small = |w: Wide| if w.is_zero() { Wide::ZERO } else { series(w, w.mul(w).neg(), |k| 2 * k + 1) };
    if (z.exponent, z.mantissa) > (TAN_PI_12.exponent, TAN_PI_12.mantissa) {
        let w = z.mul(SQRT3).add(Wide::ONE.neg()).div(z.add(SQRT3));
        PI.div_small(6).add(small(w))
    } else {
        small(z)
    }
}

/// 値の種類が非正規化数なら DE。
///
/// # 契約
/// - 後: `x` が非正規化数なら DE、他は例外なし
fn denormal(x: F80) -> Exceptions {
    if x.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE }
}

/// 丸める (不正確を立てる)。
///
/// # 契約
/// - 後: `value` を 64 ビットの仮数へ方向 `rounding` で丸め、`inexact` なら不正確 @test(math_matches_the_host_libm_within_an_ulp)
fn round(value: Wide, inexact: bool, rounding: Rounding) -> Rounded {
    value.round(inexact, Precision::Extended, rounding)
}

impl F80 {
    /// F2XM1: 2^x - 1。
    ///
    /// # 契約
    /// - 拒む: |x| > 1 の有限の値は `None` (実機は値を変えず不正確を立てる)
    /// - 後: NaN と受け付けない形は一つの値の NaN の規則。0 は同じ値、1 は 1、-1 は -0.5 (値は厳密だが不正確)。+∞ は +∞、-∞ は -1 @test(exp2_minus_1_of_the_infinities)。他は 2^x - 1 を正しく丸めた値 (不正確、非正規化数は DE) @test(math_matches_the_host_libm_within_an_ulp) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub fn exp2_minus_1(self, rounding: Rounding) -> Option<Rounded> {
        match self.class() {
            Class::Unsupported => return Some(Rounded::invalid()),
            Class::Signaling => return Some(Rounded { value: self.quieted(), raised: Exceptions::INVALID, up: false, wrapped: None }),
            Class::Infinity if self.negative() => return Some(Rounded::exact(Self::ONE.neg())),
            Class::Quiet | Class::Zero | Class::Infinity => return Some(Rounded::exact(self)),
            Class::Normal | Class::Denormal => {}
        }
        if self.abs() == F80::ONE {
            let half = F80 { significand: 1 << 63, sign_exponent: 0xBFFE };
            // 値は厳密だが、実機は不正確を立てる。
            return Some(Rounded { value: if self.negative() { half } else { F80::ONE }, raised: Exceptions::PRECISION, up: false, wrapped: None });
        }
        if self.abs().compare(F80::ONE, false).0 == Some(core::cmp::Ordering::Greater) {
            return None;
        }
        Some(round(expm1(Wide::from_f80(self).mul(LN2)), true, rounding).also(denormal(self)))
    }

    /// FYL2X (`plus_one` なら FYL2XP1): `y × log2 x` (`y × log2 (x + 1)`)。`self` が x。
    ///
    /// # 契約
    /// - 後: NaN と受け付けない形は二つの値の NaN の規則。x = -∞ と、FYL2X で負の x は無効な演算。log が ±∞ (x = +∞、FYL2X の x = ±0) なら y = 0 で無効な演算、他は y と log の符号の ∞ (FYL2X の x = ±0 で y が有限なら 0 による除算で DE は知らせない)。log が ±0 (FYL2X の x = 1、FYL2XP1 の x = ±0) なら y = ±∞ で無効な演算、他は符号の積の 0。y = ±∞ か ±0 は符号の積の ∞ か 0。FYL2XP1 で x ≤ -1 の有限の値は log を負として扱い、y が有限の 0 でない値なら x そのもの (不正確)。他は正しく丸めた値 (log が 0 でなければ厳密でも不正確)。非正規化数は DE @test(math_matches_the_host_libm_within_an_ulp) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub fn log2_times(self, y: F80, plus_one: bool, rounding: Rounding) -> Rounded {
        if let Some(special) = nan_operands(self, y) {
            return special;
        }
        let denormals = denormal_operands(self, y);
        let x = self;
        let log = match x.class() {
            Class::Infinity if x.negative() => return Rounded::invalid(),
            Class::Infinity => Log::Infinite(false),
            Class::Zero if plus_one => Log::Zero(x.negative()),
            Class::Zero => Log::Infinite(true),
            // NaN と受け付けない形は、上の二つの値の NaN の規則で返した。
            Class::Quiet | Class::Signaling | Class::Unsupported => return Rounded::invalid(),
            Class::Normal | Class::Denormal if x.negative() && !plus_one => return Rounded::invalid(),
            Class::Normal | Class::Denormal if x == F80::ONE && !plus_one => Log::Zero(false),
            Class::Normal | Class::Denormal => Log::Finite(if plus_one { x.negative() } else { x.exponent() < 0x3FFF }),
        };
        let sign = |negative: bool| y.negative() != negative;
        match (log, y.class()) {
            (Log::Infinite(_), Class::Zero) | (Log::Zero(_), Class::Infinity) => Rounded::invalid(),
            (Log::Infinite(negative) | Log::Finite(negative), Class::Infinity) => {
                Rounded::exact(F80::infinity(sign(negative))).also(denormals)
            }
            (Log::Infinite(negative), _) if x.class() == Class::Zero => {
                Rounded { value: F80::infinity(sign(negative)), raised: Exceptions::ZERO_DIVIDE, up: false, wrapped: None }
            }
            (Log::Infinite(negative), _) => Rounded::exact(F80::infinity(sign(negative))).also(denormals),
            (Log::Zero(negative), _) | (Log::Finite(negative), Class::Zero) => Rounded::exact(F80::zero(sign(negative))).also(denormals),
            (Log::Finite(_), _) if plus_one && x.compare(F80::ONE.neg(), false).0 != Some(core::cmp::Ordering::Greater) => {
                // 定義の外 (x ≤ -1): 実機 (Xeon) は x をそのまま返し、不正確を立てる。
                Rounded { value: x, raised: Exceptions::PRECISION.with(denormals), up: false, wrapped: None }
            }
            (Log::Finite(_), _) => {
                let log = if plus_one { log2_plus_one(x) } else { log2(x) };
                round(Wide::from_f80(y).mul(log), true, rounding).also(denormals)
            }
        }
    }

    /// FPATAN: `atan2(y, self)` (`self` が x)。
    ///
    /// # 契約
    /// - 後: NaN と受け付けない形は二つの値の NaN の規則。y = ±0 は x が正か +0 なら y、負か -0 なら y の符号の π。x = ±0 で y が 0 でなければ ±π/2。y = ±∞ は x = +∞ で ±π/4、-∞ で ±3π/4、有限で ±π/2。x = +∞ で y が有限なら y の符号の 0、-∞ なら ±π。他は正しく丸めた値 (不正確、非正規化数は DE) @test(math_matches_the_host_libm_within_an_ulp) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub fn atan2(self, y: F80, rounding: Rounding) -> Rounded {
        if let Some(special) = nan_operands(self, y) {
            return special;
        }
        let denormals = denormal_operands(self, y);
        let x = self;
        let signed = |value: Wide| if y.negative() { value.neg() } else { value };
        let constant = |value: Wide| round(signed(value), true, rounding).also(denormals);
        let half_pi = Wide { exponent: 0, ..PI };
        let quarter_pi = Wide { exponent: -1, ..PI };
        let (y_class, x_class) = (y.class(), x.class());
        if y_class == Class::Zero {
            return if x.negative() { constant(PI) } else { Rounded::exact(y).also(denormals) };
        }
        if y_class == Class::Infinity {
            return match x_class {
                Class::Infinity if x.negative() => constant(PI.add(quarter_pi.neg())),
                Class::Infinity => constant(quarter_pi),
                Class::Zero | Class::Denormal | Class::Normal | Class::Quiet | Class::Signaling | Class::Unsupported => constant(half_pi),
            };
        }
        if x_class == Class::Zero {
            return constant(half_pi);
        }
        if x_class == Class::Infinity {
            return if x.negative() { constant(PI) } else { Rounded::exact(F80::zero(y.negative())).also(denormals) };
        }
        let (a, b) = (Wide::from_f80(y.abs()), Wide::from_f80(x.abs()));
        let angle = if (a.exponent, a.mantissa) <= (b.exponent, b.mantissa) {
            atan_unit(a.div(b))
        } else {
            half_pi.add(atan_unit(b.div(a)).neg())
        };
        let angle = if x.negative() { PI.add(angle.neg()) } else { angle };
        round(signed(angle), true, rounding).also(denormals)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::testing::{apart, f64_of, of};
    use proptest::prelude::*;

    /// 分けた値 m は指数だけを変えた同じ仮数で、m × 2^e は元の値。仮数の上位 64 ビットが √2 × 2^63 の整数部
    /// 以下なら [1, 2)、超えれば [½, 1) (境目の両側と端を確かめる)。
    #[test]
    fn split_values_land_between_the_square_roots_of_a_half_and_two() {
        let at_root = u128::from(SQRT2_SIGNIFICAND) << 64;
        let cases = [(1u128 << 127, 0), (at_root, 0), (at_root | u128::from(u64::MAX), 0), (at_root + (1 << 64), -1), (u128::MAX, -1)];
        for exponent in [-1000i32, -1, 0, 1, 1000] {
            for (mantissa, want) in cases {
                let (e, m) = split_sqrt2(Wide { negative: false, exponent, mantissa });
                assert_eq!((m.negative, m.exponent, m.mantissa), (false, want, mantissa), "{exponent} {mantissa:#x}");
                assert_eq!(e + m.exponent, exponent);
            }
        }
    }

    #[test]
    fn constants_are_the_rounded_values() {
        // 64 ビットへ丸めた値は x87 の定数 (FLDLN2・FLDL2E・FLDPI) の仮数と同じ。
        assert_eq!(LN2.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0xB172_17F7_D1CF_79AC);
        assert_eq!(LOG2E.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0xB8AA_3B29_5C17_F0BC);
        assert_eq!(PI.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0xC90F_DAA2_2168_C235);
        let three = SQRT3.mul(SQRT3);
        assert!(three.add(Wide::from_fixed(-3, 0)).exponent < -120);
        // tan(π/12) = 2 - √3。
        let two = Wide::from_fixed(2, 0);
        assert!(TAN_PI_12.add(SQRT3).add(two.neg()).exponent < -120);
        assert_eq!(TAN_PI_12.exponent, -2);
    }

    #[test]
    fn exp2_minus_1_of_the_infinities() {
        // +∞ は +∞、-∞ は -1 (どちらも厳密)。
        assert_eq!(F80::infinity(false).exp2_minus_1(Rounding::Nearest), Some(Rounded::exact(F80::infinity(false))));
        assert_eq!(F80::infinity(true).exp2_minus_1(Rounding::Nearest), Some(Rounded::exact(F80::ONE.neg())));
    }

    proptest! {
        /// 64 ビットの仮数の結果を f64 へ丸めたものは、ホストの libm と f64 の最後のビットの一つ分まで同じ。
        #[test]
        fn math_matches_the_host_libm_within_an_ulp(x in -1.0f64..1.0, y in -1.0e3f64..1.0e3, big in 1.0e-300f64..1.0e300) {
            prop_assume!(x.abs() > 1.0e-300 && y.abs() > 1.0e-300);
            let e = of(x).exp2_minus_1(Rounding::Nearest).map_or(f64::NAN, f64_of);
            let want = libm::expm1(x * core::f64::consts::LN_2);
            prop_assert!(apart(e, want) <= 2, "2^x-1 {} {} {}", x, e, want);
            let l = f64_of(of(big).log2_times(of(y), false, Rounding::Nearest));
            prop_assert!(apart(l, y * libm::log2(big)) <= 2, "y log2 x {} {} {} {}", y, big, l, y * libm::log2(big));
            let p = f64_of(of(x * 0.29).log2_times(of(y), true, Rounding::Nearest));
            let want = y * libm::log1p(x * 0.29) / core::f64::consts::LN_2;
            prop_assert!(apart(p, want) <= 2, "y log2(x+1) {} {} {} {}", y, x, p, want);
            let a = f64_of(of(x).atan2(of(y), Rounding::Nearest));
            prop_assert!(apart(a, libm::atan2(y, x)) <= 1, "atan2 {} {} {} {}", y, x, a, libm::atan2(y, x));
        }
    }
}

#[cfg(kani)]
mod proofs;
