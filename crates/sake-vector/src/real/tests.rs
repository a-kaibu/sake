//! 四則と整数からの変換を、SSE の命令の実装 (sake-cpu の ieee、実 CPU と照らしてある) と照らす。

use proptest::prelude::*;
use sake_cpu::f80::F80;
use sake_cpu::ieee::{self, Mode, Size};

use super::{Double, FAR_TURNS, Real};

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
        prop_assert_eq!(u64::from((x + y).bits()), ieee::add(Size::Single, wide_a, wide_b, false, Mode::NEAREST).bits);
        prop_assert_eq!(u64::from((x - y).bits()), ieee::add(Size::Single, wide_a, wide_b, true, Mode::NEAREST).bits);
        prop_assert_eq!(u64::from((x * y).bits()), ieee::mul(Size::Single, wide_a, wide_b, Mode::NEAREST).bits);
        prop_assert_eq!(u64::from((x / y).bits()), ieee::div(Size::Single, wide_a, wide_b, Mode::NEAREST).bits);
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
