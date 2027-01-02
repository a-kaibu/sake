//! 四則と整数からの変換を、SSE の命令の実装 (sake-cpu の ieee、実 CPU と照らしてある) と照らす。

use sake_cpu::Operands;
use proptest::prelude::*;
use sake_cpu::f80::F80;
use sake_cpu::ieee::{self, Mode, Size};

use super::{Double, FAR_TURNS, Lowered, Real, Single as _, bearing, bell, displayed, heading, light, shown};

/// 数のビット列。0・無限大・NaN・非正規化数・境の数がよく出る。
fn bits() -> impl Strategy<Value = u32> {
    let edges = vec![0u32, 1, 0x007f_ffff, 0x0080_0000, 0x3f80_0000, 0x7f7f_ffff, 0x7f80_0000, 0x7f80_0001, 0x7fa0_0000, 0x7fc0_0000, 0x7fff_ffff];
    prop_oneof![any::<u32>(), (prop::sample::select(edges), any::<bool>()).prop_map(|(bits, negative)| if negative { bits | 0x8000_0000 } else { bits })]
}

/// 三角関数の命令の範囲の外 (2^63 以上) の全ての指数と、仮数の端と間: FPREM1 は二度までで終わり、余りは範囲に入る。
#[test]
fn huge_angles_come_into_range() {
    for exponent in 190u32..255 {
        for fraction in (0..0x80_0000u32).step_by(0x1001).chain([0x7f_ffff]) {
            for sign in [0, 0x8000_0000] {
                let first = F80::from_f32_bits(sign | exponent << 23 | fraction).value.remainder(FAR_TURNS, true);
                let last = if first.partial { first.value.value.remainder(FAR_TURNS, true) } else { first };
                assert!(!last.partial);
                assert!(last.value.value.sign_exponent & 0x7fff < 0x3fff + 63);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn real_arithmetic_matches_the_cpu(a in bits(), b in bits(), whole in any::<i32>()) {
        let (x, y) = (Real::from_bits(a), Real::from_bits(b));
        let (wide_a, wide_b) = (u64::from(a), u64::from(b));
        prop_assert_eq!(u64::from((x + y).bits()), ieee::add(Size::Single, Operands { a: wide_a, b: wide_b }, false, Mode::NEAREST).bits);
        prop_assert_eq!(u64::from((x - y).bits()), ieee::add(Size::Single, Operands { a: wide_a, b: wide_b }, true, Mode::NEAREST).bits);
        prop_assert_eq!(u64::from((x * y).bits()), ieee::mul(Size::Single, Operands { a: wide_a, b: wide_b }, Mode::NEAREST).bits);
        prop_assert_eq!(u64::from((x / y).bits()), ieee::div(Size::Single, Operands { a: wide_a, b: wide_b }, Mode::NEAREST).bits);
        let nearest = f64::from(whole);
        let error = |bits: u32| (f64::from(f32::from_bits(bits)) - nearest).abs();
        let got = Real::from_int(whole).bits();
        prop_assert!(error(got) <= error(got.wrapping_add(1)) && error(got) <= error(got.wrapping_sub(1)));
    }

    #[test]
    fn double_arithmetic_matches_the_host(a in bits(), b in bits(), c in bits()) {
        let host = |value: u32| f64::from(f32::from_bits(value));
        let same = |got: Real, want: f64| {
            let single = ieee::convert(Size::Double, Size::Single, want.to_bits(), Mode::NEAREST).bits;
            u64::from(got.bits()) == single || f32::from_bits(got.bits()).is_nan() && want.is_nan()
        };
        let [x, y, z] = [a, b, c].map(|value| Double::of(Real::from_bits(value)));
        prop_assert!(same((x * y + z).real(), host(a) * host(b) + host(c)));
        prop_assert!(same((x / y + -z).real(), host(a) / host(b) - host(c)));
        prop_assert!(same((x - y).real(), host(a) - host(b)));
        prop_assert!(same(x.root().real(), host(a).sqrt()));
        prop_assert!(same(x.floored().real(), host(a).floor()));
    }

    #[test]
    fn products_and_sums_are_rounded_once(a in bits(), b in bits(), c in bits()) {
        let got = Real::from_bits(a).times_plus(Real::from_bits(b), Real::from_bits(c)).bits();
        let want = f32::from_bits(a).mul_add(f32::from_bits(b), f32::from_bits(c));
        prop_assert!(got == want.to_bits() || f32::from_bits(got).is_nan() && want.is_nan());
    }
}

proptest! {
    #[test]
    fn a_small_number_rounds_to_the_nearest_integer(halves in -1000..1000_i32) {
        let value = Real::from_int(halves) * Real::HALF;
        prop_assert_eq!(value.to_int().cast_signed(), halves.strict_add(1).div_euclid(2));
    }

    #[test]
    fn a_remainder_of_whole_numbers_is_the_truncated_remainder(left in -5000..5000_i32, right in 1..300_i32) {
        let found = Real::from_int(left).remainder(Real::from_int(right));
        let expected = left.strict_rem(right);
        // 余りが 0 の時の符号は割られる数のもの。
        let agrees = if expected == 0 { found.is_zero() } else { found == Real::from_int(expected) };
        prop_assert!(agrees);
    }

    #[test]
    fn a_sine_and_a_cosine_are_on_the_circle(degrees in -720..720_i32) {
        let angle = Real::from_int(degrees);
        let near = |(sine, cosine): (Real, Real)| (sine * sine + cosine * cosine - Real::ONE).abs().below(Real::of(1e-5));
        prop_assert!(near(angle.sin_cos_degrees()));
        prop_assert!(near((angle * super::RADIANS).trig(sake_cpu::f80::Function::SinCos)));
        let (sine, cosine) = Double::sin_cos_degrees(angle);
        prop_assert!(near((sine.real(), cosine.real())));
    }

    #[test]
    fn a_heading_lies_between_the_half_turns(across in -100..100_i32, down in -100..100_i32) {
        let found = heading(Real::from_int(across), Real::from_int(down));
        prop_assert!(found.abs().at_most(Real::of(180.0)));
    }

    #[test]
    fn brighter_light_is_never_shown_darker(value in any::<u8>(), step in 0..1023_u16, long in 0..3354_u16) {
        prop_assert!(light(value).at_most(light(value.saturating_add(1))));
        prop_assert!(shown(step) <= shown(step.strict_add(1)));
        prop_assert!(displayed(long) <= displayed(long.strict_add(1)));
    }

    #[test]
    fn the_two_halves_of_a_bell_add_to_one(step in any::<u8>()) {
        prop_assert!(((bell(step) + bell(255_u8.strict_sub(step))) - Real::ONE).abs().below(Real::of(1e-4)));
    }
}

proptest! {
    #[test]
    fn an_angle_points_back(degrees in -179i32..180) {
        let radians = f64::from(degrees) * core::f64::consts::PI / 180.0;
        let (sin, cos) = Double::exact(radians).sin_cos();
        let back = bearing(cos, sin);
        prop_assert!((f64::from(f32::from_bits(back.bits())) - radians).abs() < 1e-6);
    }
}

/// `answer` が `exact` (誤差の無い和 `high + low`) 以下の最大の単精度の数か。
fn largest_not_above(answer: f32, high: f64, low: f64) -> bool {
    let not_above = |value: f32| {
        let difference = high - f64::from(value);
        difference >= -low
    };
    not_above(answer) && !not_above(answer.next_up())
}

/// 有限の単精度の数。
fn finite() -> impl Strategy<Value = f32> {
    bits().prop_map(f32::from_bits).prop_filter("finite", |value| value.is_finite())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// 和は二つに分けた誤差の無い和、積は倍精度で誤差の無い積と比べる。
    #[test]
    fn lowered_arithmetic_is_the_largest_number_not_above_the_exact_answer(a in finite(), b in finite(), whole in any::<i32>()) {
        let [x, y] = [a, b].map(|value| Lowered::of(Real::of(value)));
        let sum = |p: f64, q: f64| {
            let high = p + q;
            let second = high - p;
            (high, (p - (high - second)) + (q - second))
        };
        let value = |lowered: Lowered| f32::from_bits(lowered.real().bits());
        for (answer, (high, low)) in [
            (value(x + y), sum(f64::from(a), f64::from(b))),
            (value(x - y), sum(f64::from(a), -f64::from(b))),
            (value(x * y), (f64::from(a) * f64::from(b), 0.0)),
            (value(Lowered::whole(whole)), (f64::from(whole), 0.0)),
        ] {
            prop_assert!(largest_not_above(answer, high, low), "{answer} {high} {low}");
        }
        if b != 0.0 {
            // 商 q が a / b 以下の最大 ⇔ q b が b の向きに a を超えず、次の数は超える (倍精度の積は誤差が無い)。
            let within = |q: f32| {
                let product = f64::from(q) * f64::from(b);
                if b > 0.0 { product <= f64::from(a) } else { product >= f64::from(a) }
            };
            let quotient = value(x / y);
            prop_assert!(within(quotient) && !within(quotient.next_up()), "{a} / {b} = {quotient}");
        }
    }
}
