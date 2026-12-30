//! 計算の数の性質。指定の丸め方と単精度の精度の外側にある規則は実機の答え (guest/dxmath.golden など) が受け持つ。ここでは、どの入力でも
//! 成り立つべきことを確かめる: 既定の環境の答えは IEEE 754 の答えで、旗は合わせる順によらず、符号の操作は符号のビットだけを変える。

use core::ops::{Add, Div, Mul, Neg, Sub};

use proptest::prelude::*;
use sake_cpu::f80::{Exceptions, Function};
use sake_cpu::ieee::Mode;

use super::{Angle, Floats, Raised, Single};
use crate::x87::HugeAngle;

/// Windows の既定の制御語 (倍精度・最も近い値へ丸める)。
const WINDOWS: u16 = 0x027F;

fn floats() -> Floats {
    Floats::new(Mode::NEAREST, WINDOWS)
}

/// NaN でない単精度のビット (NaN の選び方は命令ごとの規則で、IEEE は決めない)。
fn number() -> impl Strategy<Value = u32> {
    any::<u32>().prop_filter("NaN", |bits| !f32::from_bits(*bits).is_nan())
}

fn raised() -> impl Strategy<Value = Raised> {
    (any::<u16>(), any::<u16>()).prop_map(|(sse, x87)| Raised::sse(Exceptions::from_bits(sse)).with(Raised::x87(Exceptions::from_bits(x87))))
}

/// 単精度の答えのビット。NaN はどれも同じと見なす。
fn same(bits: u32, expected: f32) -> bool {
    if expected.is_nan() { f32::from_bits(bits).is_nan() } else { bits == expected.to_bits() }
}

/// 角。0 の近くと、命令の範囲 (2^63) の両側が出やすい。
fn angle() -> impl Strategy<Value = f32> {
    prop_oneof![-1000.0f32..1000.0, any::<f32>().prop_filter("有限でない", |angle| angle.is_finite()), 9.0e18f32..9.4e18]
}

/// 倍精度で計算した `expected` を単精度へ丸めたものと、隣までの違いか。
fn near(bits: u32, expected: f64) -> bool {
    [expected, expected * (1.0 + f64::from(f32::EPSILON)), expected * (1.0 - f64::from(f32::EPSILON))].iter().any(|each| same(bits, rounded(*each)))
}

/// 倍精度を単精度へ丸めた値。
fn rounded(value: f64) -> f32 {
    f32::from_bits(sake_cpu::f80::F80::from_f64_bits(value.to_bits()).value.to_f32_bits(sake_cpu::f80::Rounding::Nearest).0)
}

/// 命令が読める角の範囲。
const RANGE: f32 = 9_223_372_036_854_775_808.0;

proptest! {
    #![proptest_config(ProptestConfig { cases: 2048, ..ProptestConfig::default() })]

    #[test]
    fn single_arithmetic_is_ieee(a in number(), b in number()) {
        let (x, y) = (floats().single(a), floats().single(b));
        let (p, q) = (f32::from_bits(a), f32::from_bits(b));
        prop_assert!(same(x.add(y).bits(), p.add(q)));
        prop_assert!(same(x.sub(y).bits(), p.sub(q)));
        prop_assert!(same(x.mul(y).bits(), p.mul(q)));
        prop_assert!(same(x.div(y).bits(), p.div(q)));
    }

    /// 倍精度の精度の x87 の演算を一度単精度へ丸めると、単精度の演算と同じになる (精度が二倍より二ビット多いので、二度の丸めは一度と同じ)。
    #[test]
    fn wide_arithmetic_rounds_like_single(a in number(), b in number()) {
        let (x, y) = (floats().single(a), floats().single(b));
        let (p, q) = (f32::from_bits(a), f32::from_bits(b));
        prop_assert!(same(x.wide().add(y).single().bits(), p.add(q)));
        prop_assert!(same(x.wide().sub(y).single().bits(), p.sub(q)));
        prop_assert!(same(x.sub(y.wide()).single().bits(), p.sub(q)));
        prop_assert!(same(x.wide().mul(y.wide()).single().bits(), p.mul(q)));
        prop_assert!(same(x.wide().div(y).single().bits(), p.div(q)));
        prop_assert!(same(x.div(y.wide()).single().bits(), p.div(q)));
        prop_assert!(same(x.wide().root().single().bits(), p.sqrt()));
    }

    /// 倍精度の和と積を一度単精度へ丸めると、単精度の演算と同じになる (上と同じ理由)。
    #[test]
    fn double_arithmetic_rounds_like_single(a in number(), b in number()) {
        let (x, y) = (floats().single(a).double(), floats().single(b).double());
        let (p, q) = (f32::from_bits(a), f32::from_bits(b));
        prop_assert!(same(x.add(y).single().bits(), p.add(q)));
        prop_assert!(same(x.mul(y).single().bits(), p.mul(q)));
    }

    #[test]
    fn widening_and_back_keeps_the_bits(a in number()) {
        let value = floats().single(a);
        prop_assert_eq!(value.wide().single().bits(), a);
        prop_assert_eq!(value.copied().bits(), a);
        prop_assert_eq!(value.double().single().bits(), a);
    }

    #[test]
    fn signs_touch_only_the_sign_bit(a in any::<u32>()) {
        let value = floats().single(a);
        prop_assert_eq!(value.neg().bits(), a ^ 0x8000_0000);
        prop_assert_eq!(value.abs().bits(), a & 0x7FFF_FFFF);
        prop_assert_eq!(value.neg().neg().bits(), a);
    }

    #[test]
    fn raised_flags_join_in_any_order(a in raised(), b in raised(), c in raised()) {
        prop_assert_eq!(a.with(b), b.with(a));
        prop_assert_eq!(a.with(b).with(c), a.with(b.with(c)));
        prop_assert_eq!(a.with(a), a);
        prop_assert_eq!(a.with(Raised::default()), a);
    }

    /// 答えの旗は、入力の旗を失わない。
    #[test]
    fn operations_keep_the_operands_flags(a in number(), b in number(), earlier in raised()) {
        let (x, y) = (floats().single(a).after(earlier), floats().single(b));
        for answer in [x.add(y), x.mul(y), x.wide().add(y).single(), x.double().single()] {
            let (order, raised) = answer.order(answer);
            prop_assert!(order.is_some() || f32::from_bits(answer.bits()).is_nan());
            prop_assert_eq!(raised.with(earlier), raised);
        }
    }

    /// 三角関数は、範囲の中では数学の値に最も近い単精度の値かその隣で、範囲の外は拒む。旗は入力のものを失わない。
    #[test]
    fn trigonometry_is_close_to_the_true_value(angle in angle(), earlier in raised()) {
        let value = floats().single(angle.to_bits()).after(earlier);
        let truth = f64::from(angle);
        for (function, expected) in [(Function::Sin, libm::sin(truth)), (Function::Cos, libm::cos(truth)), (Function::Tan, libm::tan(truth))] {
            let double = value.double().trig(function);
            let wide = value.wide().trig(function);
            if angle.abs() >= RANGE {
                prop_assert!(matches!(double, Err(HugeAngle)));
                prop_assert!(matches!(wide, Err(HugeAngle)));
                continue;
            }
            let (Ok(double), Ok(wide)) = (double, wide) else { return Err(TestCaseError::fail("範囲の中の角を拒んだ")) };
            prop_assert!(near(double.single().bits(), expected), "{function:?} {angle}");
            prop_assert_eq!(double.single().order(value).1.with(earlier), double.single().order(value).1);
            // x87 の円周率は 66 ビットなので、大きな角では数学の値から離れる。
            if angle.abs() < 1000.0 {
                prop_assert!(near(wide.single().bits(), expected), "{function:?} {angle}");
            }
        }
    }

    /// sin と cos を一度に求める命令は、範囲の中では一つずつ求めた答えと同じ。範囲の外では元の値と空の登録の不定値が残り、何番目の角かの積み重ねの誤りが立つ。
    #[test]
    fn both_functions_at_once_match_each_alone(angle in angle(), second in any::<bool>()) {
        let value = floats().single(angle.to_bits()).wide();
        let (sin, cos) = value.sin_cos(if second { Angle::Second } else { Angle::First });
        if angle.abs() >= RANGE {
            prop_assert!(f32::from_bits(sin.single().bits()).is_nan());
            prop_assert_eq!(cos.single().bits(), angle.to_bits());
            prop_assert_eq!(Raised::of(&[sin.single()]).popped(), 1);
            // 積み重ねの誤りは角ごとに一度だけ数える。もう一つの角も外なら二度になる。
            prop_assert_eq!(Raised::of(&[sin.single(), cos.single()]).popped(), 1);
            let other = value.sin_cos(if second { Angle::First } else { Angle::Second });
            prop_assert_eq!(Raised::of(&[sin.single(), other.1.single()]).popped(), 2);
        } else {
            for (both, function) in [(sin, Function::Sin), (cos, Function::Cos)] {
                prop_assert_eq!(both.single().bits(), value.trig(function).map_err(|_| TestCaseError::fail("範囲の中の角を拒んだ"))?.single().bits());
            }
        }
    }

    /// 二つの辺からの角は、数学の値に最も近い単精度の値かその隣。
    #[test]
    fn the_angle_of_two_sides_is_close_to_the_true_value(y in number(), x in number()) {
        let (tall, wide) = (floats().single(y), floats().single(x));
        let expected = libm::atan2(f64::from(f32::from_bits(y)), f64::from(f32::from_bits(x)));
        prop_assert!(near(tall.double().angle_from(wide.double()).single().bits(), expected));
        prop_assert!(near(tall.wide().angle_from(wide.wide()).single().bits(), expected));
    }

    /// まとめて載せた値は順もビットもそのままで旗が無く、旗はどの値のものも一つに合わさる。0 かどうかは符号によらず、NaN は 0 でない。
    #[test]
    fn values_travel_with_their_flags(words in any::<[u32; 4]>(), earlier in proptest::array::uniform4(raised()), zero in any::<bool>()) {
        let values = floats().singles(words);
        prop_assert_eq!(values.map(Single::bits), words);
        prop_assert_eq!(Raised::of(&values), Raised::default());
        let [a, b, c, d] = values;
        let [first, second, third, fourth] = earlier;
        let flagged = [a.after(first), b.after(second), c.after(third), d.after(fourth)];
        prop_assert_eq!(Raised::of(&flagged), first.with(second).with(third).with(fourth));
        let value = if zero { floats().single(words[0] & 0x8000_0000) } else { a };
        prop_assert_eq!(value.is_zero().0, f32::from_bits(value.bits()) == 0.0);
        prop_assert_eq!(value.after(first).is_zero().1, value.is_zero().1.with(first));
        // 倍精度の符号も、符号のビットだけを変える。
        prop_assert_eq!(f32::from_bits(a.double().flipped().single().bits()).is_nan(), f32::from_bits(a.bits()).is_nan());
        if !f32::from_bits(a.bits()).is_nan() {
            prop_assert_eq!(a.double().flipped().single().bits(), a.bits() ^ 0x8000_0000);
        }
    }
}

proptest::proptest! {
    #[test]
    fn raised_flags_stay_on_the_cpu(sse in proptest::num::u16::ANY, x87 in proptest::num::u16::ANY) {
        let mut cpu = sake_cpu::Cpu::new(0);
        let raised = crate::Raised::sse(sake_cpu::f80::Exceptions::from_bits(sse)).with(crate::Raised::x87(sake_cpu::f80::Exceptions::from_bits(x87)));
        raised.settle(&mut cpu);
        let once = (cpu.sse.mxcsr_bits(), cpu.fpu.status());
        crate::Raised::default().settle(&mut cpu);
        proptest::prop_assert_eq!((cpu.sse.mxcsr_bits(), cpu.fpu.status()), once);
    }
}
