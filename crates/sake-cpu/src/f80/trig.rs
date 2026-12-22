//! 三角関数 (FSIN・FCOS・FSINCOS・FPTAN)。
//!
//! 引数は |x| < 2^63 だけを受け、それ以上は範囲の外 (C2 = 1、ST(0) は変えない)。π/2 の倍数を引く簡約は、
//! 実機と同じく 66 ビットの π の近似 (0xC90FDAA22168C234C の上位 66 ビット) で厳密に行い、残りの
//! |r| ≤ π/4 の sin と cos を 128 ビットの仮数 ([`Wide`]) のテイラー級数で求めてから丸める。
//! 結果は簡約した引数について正しく丸めた値で、実機の x87 との差は最後のビットの一つ分まで
//! (checks/x86-oracle が確かめる)。実機の値はそれ自体が 1 ulp ずれることがあり、C1 はその実機の値の
//! 切り上げなので、値がずれたときは C1 も合わないことがある。精度の制御は効かない (実機も効かない)。
//!
//! C のランタイムの数学関数は同じ級数を、答えの全ての桁に届く π で簡約して使う ([`Pi::Full`])。

use super::wide::Wide;
use super::{BIAS, Class, Exceptions, F80, Precision, Rounded, Rounding, Wrapped};

/// 実機の簡約に使う π × 2^64 の 66 ビットの近似。
const PI_66: u128 = 0x3_243F_6A88_85A3_08D3;
// FLDPI の切り捨てた 64 ビットの仮数 C90FDAA22168C234 の下に、π の続きの 2 ビット (11) を足したもの。
const _: () = assert!(PI_66 >> 2 == 0xC90F_DAA2_2168_C234 && PI_66 % 4 == 3);
/// 実機がこの指数より小さい引数で級数を使わない境目 (checks/x86-oracle で測った)。
const TINY: i32 = -68;

/// π から [`PI_66`] ÷ 2^64 を引いた残りの半分 × 2^193 (π の続きの 125 ビット)。
const HALF_PI_REST: i128 = 0x1319_8A2E_0370_7344_A409_3822_299F_31D0;

/// 引数の簡約に使う π。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pi {
    /// x87 の命令の 66 ビットの近似。
    Chip,
    /// C のランタイムの数学関数の、答えの全ての桁に届く π (ここでは 191 ビット)。
    Full,
}

/// 三角関数の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trig {
    /// 範囲の外 (|x| ≥ 2^63): C2 = 1 で ST(0) を変えない。
    OutOfRange,
    /// 値 (FSINCOS・FPTAN は二つ)。
    Values(Rounded, Rounded),
}

/// 簡約した引数: x = q × π/2 + r。`pi` が [`Pi::Chip`] なら |r| ≤ π/4。[`Pi::Full`] は同じ q で残りを直すので、|r| は π/4 を |x| × 2^-67 まで超える。
///
/// # 契約
/// - 前: `x` は 0 でない有限の値で |x| < 2^63 @caller
/// - 後: (q を 4 で割った余り、r)。r は `pi` の値について、近似なら厳密、全ての桁なら 2^-130 まで正しい @test(reduced_arguments_drift_like_the_66_bit_pi) @test(the_full_pi_reaches_the_last_bit_of_a_double)
///
/// 篩型で絞らない: 引数の還元はビットの並びの算術で、象限の番号は篩型に載らない
#[flux_rs::spec(fn(F80, Pi) -> (u8, Wide))]
fn reduce(x: F80, pi: Pi) -> (u8, Wide) {
    let (exponent, significand) = x.unpack();
    let unbiased = exponent - BIAS;
    if unbiased <= -2 {
        return (0, Wide::from_f80(x.abs()));
    }
    // |x| × 2^64 = significand × 2^(unbiased + 1) は 2^127 より小さい整数。
    let scaled = u128::from(significand) << u32::try_from(unbiased + 1).unwrap_or(0);
    let k = scaled / PI_66;
    let r = scaled % PI_66;
    // r ÷ 2^64 は [0, π)。π/2 の倍数で最も近いもの (0・1・2 倍) は (4r + π) ÷ 2π を切り捨てた数で、
    // π の近似 PI_66 は奇数なので丁度の半分は無い。残りを 2^65 倍の固定小数点の [-π/4, π/4] で持つ。
    // 2r と最も近い倍数の積はどちらも 2^69 より小さいので、符号つきへの変換は値を変えず、引き算も回り込まない。
    let nearest = (4 * r + PI_66) / (2 * PI_66);
    let t = (2 * r).cast_signed().wrapping_sub((nearest * PI_66).cast_signed());
    // |x| < 2^63 なので、π/2 の倍数 turns は 2^63 より小さい。
    let turns = k.wrapping_mul(2).wrapping_add(nearest);
    let [quadrant, ..] = (turns % 4).to_le_bytes();
    let r = Wide::from_fixed(t, 65);
    match pi {
        Pi::Chip => (quadrant, r),
        // 近似の π で引き足りなかった turns × (π/2 の残り) を引く。
        Pi::Full => (quadrant, r.add(Wide::from_fixed(turns.cast_signed(), 0).mul(Wide::from_fixed(HALF_PI_REST, 193)).neg())),
    }
}

/// |r| < 1 の (sin r、cos r)。
///
/// # 契約
/// - 前: |r| < 1 @caller
/// - 後: テイラー級数を項が 2^-140 より小さくなるまで足した (sin r、cos r) @test(trig_matches_the_host_libm_within_an_ulp)
fn sin_cos(r: Wide) -> (Wide, Wide) {
    if r.is_zero() {
        return (Wide::ZERO, Wide::ONE);
    }
    let square = r.mul(r);
    let (mut sin, mut cos) = (r, Wide::ONE);
    let (mut sin_term, mut cos_term) = (r, Wide::ONE);
    // 項は多くて 40 組 (n = 1, 3, …, 79)。
    for n in (1u64..80).step_by(2) {
        // sin の項 r^(2k+1)/(2k+1)!、cos の項 r^(2k)/(2k)! を、符号を替えながら次へ進める。
        cos_term = cos_term.mul(square).div_small(n.wrapping_mul(n.wrapping_add(1))).neg();
        sin_term = sin_term.mul(square).div_small(n.wrapping_add(1).wrapping_mul(n.wrapping_add(2))).neg();
        cos = cos.add(cos_term);
        sin = sin.add(sin_term);
        if sin_term.negligible(r.exponent) && cos_term.negligible(0) {
            break;
        }
    }
    (sin, cos)
}

/// FSIN・FCOS・FSINCOS・FPTAN の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// sin。
    Sin,
    /// cos。
    Cos,
    /// (sin、cos)。
    SinCos,
    /// (tan、1)。
    Tan,
}

impl F80 {
    /// 命令 (FSIN・FCOS・FSINCOS・FPTAN) の三角関数。
    ///
    /// # 契約
    /// - 後: 66 ビットの π で簡約した [`F80::trig_by`] の答え @test(trig_matches_the_host_libm_within_an_ulp) @test(small_zero_and_huge_arguments_follow_the_measured_rules)
    #[must_use]
    pub fn trig(self, function: Function, rounding: Rounding) -> Trig {
        self.trig_by(Pi::Chip, function, rounding)
    }

    /// `pi` で簡約する三角関数。NaN・受け付けない形・無限大は全ての結果を同じ値 (静かな NaN か不定値) にする。
    ///
    /// # 契約
    /// - 後: |x| ≥ 2^63 の有限の値は範囲の外。無限大と受け付けない形は無効な演算と不定値、SNaN は無効な演算と静かにした NaN、静かな NaN はそのまま。0 は sin・tan が同じ符号の 0、cos が 1 (どれも厳密)。|x| < 2^-68 は丸めの方向によらず sin・tan が x、cos が 1 で不正確 (非正規化数の x は DE と UE、擬似非正規化数は正規化した形で DE、cos は DE)。他は簡約した引数について正しく丸めた値 (精度の制御は効かず常に 64 ビットの仮数。実機と同じ。不正確、非正規化数のオペランドは DE)。二つ目の値は FSINCOS の cos と FPTAN の 1 (一つの値の関数では一つ目と同じ) @test(trig_matches_the_host_libm_within_an_ulp) @test(small_zero_and_huge_arguments_follow_the_measured_rules)
    #[must_use]
    pub fn trig_by(self, pi: Pi, function: Function, rounding: Rounding) -> Trig {
        let one = Rounded::exact(F80::ONE);
        let both = |value: Rounded| Trig::Values(value, value);
        match self.class() {
            Class::Unsupported | Class::Infinity => return both(Rounded::invalid()),
            Class::Signaling => return both(Rounded { value: self.quieted(), raised: Exceptions::INVALID, up: false, wrapped: None }),
            Class::Quiet => return both(Rounded::exact(self)),
            Class::Zero => {
                let zero = Rounded::exact(self);
                return match function {
                    Function::Sin => Trig::Values(zero, zero),
                    Function::Cos => Trig::Values(one, one),
                    Function::SinCos | Function::Tan => Trig::Values(zero, one),
                    };
            }
            Class::Normal | Class::Denormal => {}
        }
        if crate::u16_to_i32(self.exponent()) - BIAS >= 63 {
            return Trig::OutOfRange;
        }
        let denormal = if self.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
        if crate::u16_to_i32(self.exponent()) - BIAS < TINY {
            // 実機は |x| < 2^-68 で級数を使わず、丸めの方向によらず sin x = tan x = x、cos x = 1 を返し、
            // 不正確だけを立てる (C1 = 0。非正規化数の x は DE と、結果が非正規化数なので UE も)。
            // 擬似非正規化数 (指数 0 で整数のビットが立つ) は、同じ値の正規化した形 (指数 1) にして UE は無し。
            // Xeon (Intel) で測った。CI の機械の CPU は非正規化数の x で丸めの方向に従って最後のビットを一つ動かし、
            // checks/x86-oracle はその一つ分の差を許す。
            let pseudo = denormal != Exceptions::NONE && self.significand >> 63 != 0;
            let tiny = if denormal == Exceptions::NONE || pseudo { Exceptions::NONE } else { Exceptions::UNDERFLOW };
            let x = if pseudo { F80 { significand: self.significand, sign_exponent: self.sign_exponent | 1 } } else { self };
            // 隠していない下位桁あふれでは、x を正規化して指数を 24576 ずらした値を書く (不正確も立てる。実機で確かめた)。
            let wrapped = self.tiny_wrapped().map(|wrapped| Wrapped { inexact: true, ..wrapped });
            let value = Rounded { value: x, raised: Exceptions::PRECISION.with(denormal).with(tiny), up: false, wrapped };
            let unit = Rounded { value: F80::ONE, raised: Exceptions::PRECISION.with(denormal), up: false, wrapped: None };
            return match function {
                Function::Sin => Trig::Values(value, value),
                Function::Cos => Trig::Values(unit, unit),
                Function::SinCos => Trig::Values(value, unit),
                Function::Tan => Trig::Values(value, one),
            };
        }
        let (quadrant, r) = reduce(self, pi);
        let (s, c) = sin_cos(r);
        // x = q × π/2 + r: sin x = sin r、cos r、-sin r、-cos r (q の 4 で割った余りの順)。
        let (sin, cos) = match quadrant {
            0 => (s, c),
            1 => (c, s.neg()),
            2 => (s.neg(), c.neg()),
            _ => (c.neg(), s),
        };
        let sin = if self.negative() { sin.neg() } else { sin };
        let round = |value: Wide| value.round(true, Precision::Extended, rounding).also(denormal);
        match function {
            Function::Sin => Trig::Values(round(sin), round(sin)),
            Function::Cos => Trig::Values(round(cos), round(cos)),
            Function::SinCos => Trig::Values(round(sin), round(cos)),
            Function::Tan => Trig::Values(round(sin.div(cos)), one),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::testing::{apart, of};
    use proptest::prelude::*;

    /// 128 ビットの仮数の値を f64 へ (64 ビットの仮数へ丸めてから)。
    fn wide_f64(w: Wide) -> f64 {
        super::super::testing::f64_of(w.round(false, super::super::Precision::Extended, Rounding::Nearest))
    }

    fn values(x: f64) -> (Rounded, Rounded) {
        match of(x).trig(Function::SinCos, Rounding::Nearest) {
            Trig::Values(sin, cos) => (sin, cos),
            Trig::OutOfRange => (Rounded::invalid(), Rounded::invalid()),
        }
    }

    #[test]
    fn small_zero_and_huge_arguments_follow_the_measured_rules() {
        // 2^-70 は級数を使わず x と 1 (不正確、C1 = 0)。
        let tiny = of(f64::from_bits(0x3B90_0000_0000_0001));
        for rounding in [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::Zero] {
            let Trig::Values(sin, cos) = tiny.trig(Function::SinCos, rounding) else { panic!("範囲の外") };
            assert_eq!((sin.value, sin.raised, sin.up), (tiny, Exceptions::PRECISION, false));
            assert_eq!((cos.value, cos.raised, cos.up), (F80::ONE, Exceptions::PRECISION, false));
        }
        let Trig::Values(tan, one) = F80::zero(true).trig(Function::Tan, Rounding::Nearest) else { panic!("範囲の外") };
        assert_eq!((tan, one), (Rounded::exact(F80::zero(true)), Rounded::exact(F80::ONE)));
        assert_eq!(of(9.3e18).trig(Function::Sin, Rounding::Nearest), Trig::OutOfRange);
        let Trig::Values(nan, _) = F80::INDEFINITE.trig(Function::Cos, Rounding::Nearest) else { panic!("範囲の外") };
        assert_eq!(nan, Rounded::exact(F80::INDEFINITE));
    }

    /// ちょうど 2^-68 は級数で求める (小さい側の決まりは 2^-68 より小さい値だけ)。0 の方向へ丸めると、sin は x より
    /// 小さく、cos は 1 より小さい。
    #[test]
    fn the_smallest_series_argument_is_two_to_the_minus_68() {
        let x = of(f64::from_bits(0x3BB0_0000_0000_0000));
        let Trig::Values(sin, cos) = x.trig(Function::SinCos, Rounding::Zero) else { panic!("範囲の外") };
        assert_eq!(sin.value.exponent(), x.exponent() - 1);
        assert_eq!(sin.value.significand, u64::MAX);
        assert_eq!(cos.value.significand, u64::MAX);
    }

    /// 倍精度の π の sin は、x87 の命令では π の近似の分だけずれ、全ての桁の π では正しく丸めた値になる。
    #[test]
    fn the_full_pi_reaches_the_last_bit_of_a_double() {
        let sine = |pi: Pi| {
            let Trig::Values(sin, _) = of(core::f64::consts::PI).trig_by(pi, Function::Sin, Rounding::Nearest) else { panic!("範囲の外") };
            sin.value.to_f64_bits(Rounding::Nearest).0
        };
        // 1.2246063538223773e-16 と 1.2246467991473532e-16。
        assert_eq!(sine(Pi::Chip), 0x3CA1_A600_0000_0000);
        assert_eq!(sine(Pi::Full), 0x3CA1_A626_3314_5C07);
    }

    proptest! {
        /// 全ての桁の π で簡約すると、どの大きさの引数でもホストの libm と f64 の最後のビットの一つ分まで同じ。
        #[test]
        fn the_full_pi_matches_the_host_libm(significand in 0u64..1 << 52, exponent in 0x3FDu64..0x43E, negative: bool) {
            let x = f64::from_bits(u64::from(negative) << 63 | exponent << 52 | significand);
            let f64_of = |value: Rounded| f64::from_bits(value.value.to_f64_bits(Rounding::Nearest).0);
            let Trig::Values(sin, cos) = of(x).trig_by(Pi::Full, Function::SinCos, Rounding::Nearest) else { panic!("範囲の外") };
            let Trig::Values(tan, _) = of(x).trig_by(Pi::Full, Function::Tan, Rounding::Nearest) else { panic!("範囲の外") };
            prop_assert!(apart(f64_of(sin), libm::sin(x)) <= 1, "sin {} {} {}", x, f64_of(sin), libm::sin(x));
            prop_assert!(apart(f64_of(cos), libm::cos(x)) <= 1, "cos {} {} {}", x, f64_of(cos), libm::cos(x));
            prop_assert!(apart(f64_of(tan), libm::tan(x)) <= 1, "tan {} {} {}", x, f64_of(tan), libm::tan(x));
        }

        /// 簡約した引数は [-π/4, π/4] に収まり、象限と合わせて元の引数の sin・cos を与える (66 ビットの π の
        /// ずれは 10^6 までなら 10^-13 より小さい)。
        #[test]
        fn reduced_arguments_stay_within_a_quarter_of_pi(x in 0.5f64..1.0e6) {
            let (quadrant, r) = reduce(of(x), Pi::Chip);
            let r = wide_f64(r);
            prop_assert!(r.abs() <= core::f64::consts::FRAC_PI_4 * (1.0 + 1.0e-15), "{} {}", x, r);
            let (s, c) = (libm::sin(r), libm::cos(r));
            let (sin, cos) = match quadrant { 0 => (s, c), 1 => (c, -s), 2 => (-s, -c), _ => (-c, s) };
            prop_assert!((sin - libm::sin(x)).abs() < 1.0e-9 && (cos - libm::cos(x)).abs() < 1.0e-9, "{} {} {}", x, quadrant, r);
        }

        /// |x| ≤ π/4 (簡約しない) では、64 ビットの仮数の結果を f64 へ丸めたものはホストの libm の sin・cos・tan と
        /// f64 の最後のビットの一つ分まで同じ。
        #[test]
        fn trig_matches_the_host_libm_within_an_ulp(x in -0.78f64..0.78) {
            prop_assume!(x.abs() > 1.0e-300);
            let (sin, cos) = values(x);
            let f64_of = |value: Rounded| f64::from_bits(value.value.to_f64_bits(Rounding::Nearest).0);
            prop_assert!(apart(f64_of(sin), libm::sin(x)) <= 1, "sin {} {} {}", x, f64_of(sin), libm::sin(x));
            prop_assert!(apart(f64_of(cos), libm::cos(x)) <= 1, "cos {} {} {}", x, f64_of(cos), libm::cos(x));
            let Trig::Values(tan, one) = of(x).trig(Function::Tan, Rounding::Nearest) else { panic!("範囲の外") };
            prop_assert!(apart(f64_of(tan), libm::tan(x)) <= 1, "tan {} {} {}", x, f64_of(tan), libm::tan(x));
            prop_assert_eq!(one, Rounded::exact(F80::ONE));
            prop_assert!(sin.raised.contains(Exceptions::PRECISION) && cos.raised.contains(Exceptions::PRECISION));
        }

        /// 簡約する引数では、66 ビットの π の誤差 (2^-66 ほど) が |x| に比例して効く。libm (厳密な π で簡約する) との差は
        /// |x| × 2^-62 と f64 の丸めの分より小さい。
        #[test]
        fn reduced_arguments_drift_like_the_66_bit_pi(x in -1.0e6f64..1.0e6) {
            let (sin, cos) = values(x);
            let f64_of = |value: Rounded| f64::from_bits(value.value.to_f64_bits(Rounding::Nearest).0);
            let bound = x.abs() * libm::ldexp(1.0, -62) + libm::ldexp(1.0, -52);
            prop_assert!((f64_of(sin) - libm::sin(x)).abs() <= bound, "sin {} {} {}", x, f64_of(sin), libm::sin(x));
            prop_assert!((f64_of(cos) - libm::cos(x)).abs() <= bound, "cos {} {} {}", x, f64_of(cos), libm::cos(x));
        }
    }
}
