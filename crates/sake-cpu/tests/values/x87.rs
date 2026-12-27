//! x87 の値の意味の性質。

use core::cmp::Ordering;
use proptest::prelude::*;
use sake_cpu::exec::x87::arith_loaded;
use sake_cpu::f80::{Class, Exceptions, F80, Precision, Rounding};
use sake_cpu::fpu::{C0, C1, C2, C3, LazyC1, condition, examine};
use sake_cpu::ieee::Size;
use sake_cpu::inst::x87::Arith;
use sake_cpu::Masked;
use crate::{ARITHS, KEPT, f80, normal, double, fpu, magnitude, widened, sign_of, infinity};

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, ..ProptestConfig::default() })]

    /// 例外の集まりから DE だけを除く。
    #[test]
    fn a_store_hides_only_the_denormal(bits in any::<u16>()) {
        let all = Exceptions::from_bits(bits);
        let kept = all.without_denormal();
        prop_assert!(!kept.contains(Exceptions::DENORMAL));
        prop_assert_eq!(kept.bits() | (bits & Exceptions::DENORMAL.bits()), all.bits());
    }

    /// 比べた答えの符号は、C0 が「小さいか順序が無い」、C3 が「等しいか順序が無い」、C2 が「順序が無い」。
    #[test]
    fn a_comparison_sets_the_condition_codes(a in double(), b in double(), same in any::<bool>()) {
        let order = a.partial_cmp(if same { &a } else { &b });
        let codes = condition(order);
        prop_assert_eq!(codes & !(C0 | C2 | C3), 0);
        prop_assert_eq!(codes & C2 != 0, order.is_none());
        prop_assert_eq!(codes & C0 != 0, order != Some(Ordering::Greater) && order != Some(Ordering::Equal));
        prop_assert_eq!(codes & C3 != 0, order != Some(Ordering::Greater) && order != Some(Ordering::Less));
    }

    /// FXAM の符号は、C0 が「数でないもの・無限大・空き」、C2 が「0 でない数」、C3 が「小さすぎて正規化できないもの・空き」。
    #[test]
    fn examining_names_the_class(value in f80(), present in prop::bool::weighted(0.9), negative in any::<bool>()) {
        let class = present.then(|| value.class());
        let codes = examine(class, negative);
        prop_assert_eq!(codes & !(C0 | C1 | C2 | C3), 0);
        prop_assert_eq!(codes & C1 != 0, negative);
        let any_of = |classes: &[Class]| class.is_some_and(|class| classes.contains(&class));
        prop_assert_eq!(codes & C0 != 0, !present || any_of(&[Class::Quiet, Class::Signaling, Class::Infinity]));
        prop_assert_eq!(codes & C2 != 0, any_of(&[Class::Normal, Class::Infinity, Class::Denormal]));
        prop_assert_eq!(codes & C3 != 0, !present || any_of(&[Class::Zero, Class::Denormal]));
    }

    /// 状態語の一部を書くと、選んだビットだけが替わる。待っている例外は、隠していない例外のビットと SF。
    #[test]
    fn status_bits_are_written_alone(before in fpu(), mask in any::<u16>(), value in any::<u16>()) {
        let mut after = before;
        after.set_status_bits(Masked { mask, value });
        prop_assert_eq!(after.status() & KEPT, (before.status() & !mask | value & mask) & KEPT);
        prop_assert_eq!((after.top(), after.control(), after.stack()), (before.top(), before.control(), before.stack()));

        let waiting = after.pending_error();
        prop_assert_eq!(waiting.unmasked.bits(), after.status() & !after.control() & 0x3F);
        prop_assert_eq!(waiting.stack_fault, after.status() & 0x40 != 0);
        prop_assert_eq!(after.pending(), waiting.unmasked != Exceptions::NONE);
    }

    /// 書いたスタックは ST(0) から順に読める。空きにした一つだけが読めなくなり、書けばまた読める。
    #[test]
    fn the_stack_reads_from_its_top(before in fpu(), values in prop::array::uniform8(f80()), i in 0..8u8, value in f80()) {
        let mut fpu = before;
        fpu.set_stack(values);
        prop_assert_eq!(fpu.stack(), values);
        prop_assert_eq!((fpu.top(), fpu.parts().empty), (before.top(), before.parts().empty));
        for (at, value) in (0..8u8).zip(values) {
            prop_assert_eq!(fpu.raw(at), value);
        }
        let mut freed = fpu;
        freed.free(i);
        for at in 0..8u8 {
            prop_assert_eq!(freed.st(at), if at == i { None } else { fpu.st(at) });
        }
        freed.set_st(i, value);
        prop_assert_eq!(freed.st(i), Some(value));
        prop_assert_eq!(freed.top(), before.top());
    }

    /// MM レジスタは物理的な番号の仮数で、書くと指数が全て 1 になる。MMX の状態では TOP が 0 で空きが無い。
    #[test]
    fn mm_registers_are_physical_significands(before in fpu(), i in 0..8u8, value in any::<u64>()) {
        for (at, reg) in (0..8u8).zip(before.parts().regs) {
            prop_assert_eq!(before.mm(at), reg.significand);
        }
        let mut after = before;
        after.enter_mmx().set(i, value);
        let parts = after.parts();
        prop_assert_eq!((parts.top, parts.empty), (0, 0));
        for ((at, reg), old) in (0..8u8).zip(parts.regs).zip(before.parts().regs) {
            prop_assert_eq!(reg, if at == i { F80 { significand: value, sign_exponent: u16::MAX } } else { old });
        }
    }

    /// 遅らせた C1 の番号は 1 から 15 が形と一対一で、他の番号は形が無い。
    #[test]
    fn lazy_codes_name_one_shape(code in prop_oneof![0..20u32, any::<u32>()]) {
        prop_assert_eq!(LazyC1::from_code(code).map(LazyC1::code), (1..=15).contains(&code).then_some(code));
    }

    /// 有限の値は、分けた指数と仮数から元の値に戻る。仮数は 1 以上 2 未満で同じ符号。
    #[test]
    fn extracting_splits_a_number(value in f80()) {
        let split = value.extract();
        let (exponent, significand) = (split.exponent.value, split.significand.value);
        match value.class() {
            Class::Normal | Class::Denormal => {
                prop_assert_eq!((significand.exponent(), significand.negative(), significand.significand >> 63), (0x3FFF, value.negative(), 1));
                let shift = value.significand.leading_zeros();
                prop_assert_eq!(significand.significand, value.significand << shift);
                let unbiased = i64::from(value.exponent().max(1)).saturating_sub(0x3FFF).saturating_sub(i64::from(shift));
                prop_assert_eq!(exponent, F80::from_i64(unbiased));
                let raised = if value.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
                prop_assert_eq!((split.exponent.raised, split.significand.raised), (raised, raised));
            }
            Class::Zero => {
                prop_assert_eq!((exponent.class(), exponent.negative(), significand), (Class::Infinity, true, value));
                prop_assert_eq!(split.exponent.raised, Exceptions::ZERO_DIVIDE);
            }
            Class::Infinity => {
                prop_assert_eq!((exponent.class(), exponent.negative(), significand), (Class::Infinity, false, value));
                prop_assert_eq!(split.exponent.raised, Exceptions::NONE);
            }
            Class::Quiet | Class::Signaling | Class::Unsupported => {
                let refused = value.class() != Class::Quiet;
                prop_assert_eq!(split.exponent.raised, if refused { Exceptions::INVALID } else { Exceptions::NONE });
                prop_assert_eq!((exponent, exponent.class()), (significand, Class::Quiet));
            }
        }
        prop_assert!(!split.exponent.up && !split.significand.up);
    }

    /// 実数の形で書いた値は、元の値を挟む二つの隣り合う値のうち、制御語の向きのもの。旗は、値が変わったか、小さすぎるかを言う。
    #[test]
    fn a_stored_number_is_a_neighbour(size in prop::sample::select(&[Size::Single, Size::Double][..]), near in normal(150), far in normal(1_100), control in any::<u16>()) {
        let x = match size { Size::Single => near, Size::Double => far };
        let (bits, raised, up) = match size {
            Size::Single => { let (bits, raised, up) = x.store_f32(control); (u64::from(bits), raised, up) }
            Size::Double => x.store_f64(control),
        };
        prop_assert_eq!(bits & sign_of(size) != 0, x.negative());
        let bits = bits & !sign_of(size);
        let at = magnitude(widened(size, bits));
        let of = magnitude(x);
        prop_assert_eq!(up, at > of);
        prop_assert_eq!(raised.contains(Exceptions::PRECISION), at != of);
        prop_assert!(!raised.contains(Exceptions::DENORMAL));
        // 値を挟む二つの隣り合う値。無限大の一つ上は無い。
        let lower = if up { bits.saturating_sub(1) } else { bits };
        let upper = lower.saturating_add(1);
        prop_assert!(magnitude(widened(size, lower)) <= of && of < magnitude(widened(size, upper)) || up && magnitude(widened(size, lower)) < of);
        let rounding = Rounding::from_control(control);
        match rounding {
            Rounding::Zero => prop_assert!(!up),
            Rounding::Down => prop_assert_eq!(up, x.negative() && at != of),
            Rounding::Up => prop_assert_eq!(up, !x.negative() && at != of),
            Rounding::Nearest if upper < infinity(size) => {
                let exact = |a: F80, b: F80| a.add(b, Precision::Extended, Rounding::Zero).value;
                let twice = magnitude(exact(x, x));
                let middle = magnitude(exact(widened(size, lower), widened(size, upper)));
                prop_assert_eq!(up, twice > middle || twice == middle && lower & 1 == 1);
            }
            Rounding::Nearest => {}
        }
        let smallest = infinity(size) & infinity(size).wrapping_neg();
        if bits == 0 {
            prop_assert!(raised.contains(Exceptions::UNDERFLOW));
        } else if bits < smallest {
            prop_assert_eq!(raised.contains(Exceptions::UNDERFLOW), at != of || control & Exceptions::UNDERFLOW.bits() == 0);
        } else if lower >= smallest {
            prop_assert!(!raised.contains(Exceptions::UNDERFLOW));
        }
        prop_assert_eq!(raised.contains(Exceptions::OVERFLOW), upper >= infinity(size) && (bits == infinity(size) || at != of));
    }

    /// 小さすぎる積は、下位桁あふれを隠していなければ正確でもそれを起こす。隠していれば、起きた例外だけ。
    #[test]
    fn a_tiny_result_is_refused_only_while_unmasked(a in normal(0x2100), b in normal(0x2100), short in any::<bool>(), control in any::<u16>()) {
        let cut = |value: F80| if short { F80 { significand: value.significand & 0xFFFF_0000 << 32, ..value } } else { value };
        let product = cut(a).mul(cut(b), Precision::Extended, Rounding::Nearest);
        let raised = product.raised_under(control);
        let underflow = Exceptions::UNDERFLOW;
        prop_assert!(raised.contains(product.raised));
        prop_assert_eq!(raised.bits() & !underflow.bits(), product.raised.bits() & !underflow.bits());
        if control & underflow.bits() != 0 {
            prop_assert_eq!(raised, product.raised);
        } else if product.value.exponent() == 0 {
            prop_assert!(raised.contains(underflow));
        } else if product.value.exponent() > 1 {
            prop_assert!(!raised.contains(underflow));
        }
    }

    /// メモリから読んだ相手との計算は、ホストの倍精度の計算と同じ。逆の形は、二つの値を入れ替えたもの。
    #[test]
    fn arithmetic_with_memory_matches_the_host(op in prop::sample::select(&ARITHS[..]), a in double(), b in double()) {
        let (x, y) = (F80::from_f64_bits(a.to_bits()), F80::from_f64_bits(b.to_bits()));
        let (result, raised) = arith_loaded(op, x.value, y.value, y.raised, Precision::Double, Rounding::Nearest);
        let expected = match op {
            Arith::Add => a + b,
            Arith::Mul => a * b,
            Arith::Sub => a - b,
            Arith::SubR => b - a,
            Arith::Div => a / b,
            Arith::DivR => b / a,
        };
        // 80 ビットの指数は倍精度より広いので、小さすぎる答えだけは倍精度と違う。
        let summed = matches!(op, Arith::Add | Arith::Sub | Arith::SubR);
        if expected.is_finite() && expected.abs() > f64::MIN_POSITIVE || expected == 0.0 && (summed || a == 0.0 || b == 0.0) {
            prop_assert_eq!(result.value, F80::from_f64_bits(expected.to_bits()).value);
        }
        // NaN と 0 による除算は、非正規化数より先に知らせる。
        let divided = match op { Arith::Div => b == 0.0, Arith::DivR => a == 0.0, Arith::Add | Arith::Mul | Arith::Sub | Arith::SubR => false };
        prop_assert_eq!(raised, if a.is_nan() || b.is_nan() || divided { y.raised.without_denormal() } else { y.raised });

        prop_assert_eq!(op.reversed().reversed(), op);
        if !a.is_nan() && !b.is_nan() {
            let (swapped, _) = arith_loaded(op.reversed(), y.value, x.value, Exceptions::NONE, Precision::Double, Rounding::Nearest);
            prop_assert_eq!(swapped, result);
        }
    }

    /// 合図を送る NaN をメモリから読むと静かな NaN と無効な演算になるが、計算は読む前の NaN と同じ答えになる。
    #[test]
    fn a_loaded_signal_still_counts_as_one(op in prop::sample::select(&ARITHS[..]), a in f80(), payload in 1..1u64 << 51, negative in any::<bool>()) {
        let signal = F80 { significand: 1 << 63 | payload << 11, sign_exponent: if negative { 0xFFFF } else { 0x7FFF } };
        let loaded = F80 { significand: signal.significand | 1 << 62, ..signal };
        let from = |b, raised| arith_loaded(op, a, b, raised, Precision::Extended, Rounding::Nearest).0;
        prop_assert_eq!(from(loaded, Exceptions::INVALID), from(signal, Exceptions::NONE));
        prop_assert!(from(loaded, Exceptions::INVALID).raised.contains(Exceptions::INVALID));
    }
}
