//! 計算の数の性質。指定の丸め方と単精度の精度の外側にある規則は実機の答え (guest/dxmath.golden など) が受け持つ。ここでは、どの入力でも
//! 成り立つべきことを確かめる: 既定の環境の答えは IEEE 754 の答えで、旗は合わせる順によらず、符号の操作は符号のビットだけを変える。

use core::ops::{Add, Div, Mul, Neg, Sub};

use proptest::prelude::*;
use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::Mode;

use super::{Floats, Raised};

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
}
