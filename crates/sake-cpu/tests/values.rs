//! レジスタ・フラグ・セレクタ・x87 の状態と、80 ビットの値の計算の性質。書いた所だけが変わること、番号とビットが行き来できること、
//! 値の大小や丸めの向きが数の上で正しいことを見る。

#[cfg(test)]
#[path = "values/x87.rs"]
mod x87;


use sake_isa::Operands;
use proptest::prelude::*;
use sake_cpu::alu::{Cond, bit_test, low32, sub};
use sake_cpu::exec::cpuid::{NAME, leaf};
use sake_cpu::f80::F80;
use sake_cpu::fpu::{Fpu, Parts};
use sake_cpu::ieee::Size;
use sake_cpu::inst::Seg;
use sake_cpu::inst::x87::Arith;
use sake_cpu::segment::{Selectors, is_empty};
use sake_cpu::segmented::{SegReg, Segment, Segments};
use sake_cpu::{Cpu, Flags, Part, Reg, RegRef, Width};

const WIDTHS: [Width; 3] = [Width::W8, Width::W16, Width::W32];
const ARITHS: [Arith; 6] = [Arith::Add, Arith::Mul, Arith::Sub, Arith::SubR, Arith::Div, Arith::DivR];
/// 状態語のうち、例外と SF と条件の符号。
const KEPT: u16 = 0x477F;

/// 端に寄せた 32 ビット。
fn word() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), prop::sample::select(&[0u32, 1, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, u32::MAX][..])]
}

fn f80() -> impl Strategy<Value = F80> {
    let exponent = prop_oneof![any::<u16>(), prop::sample::select(&[0u16, 0x8000, 1, 0x7FFE, 0x7FFF, 0xFFFF, 0x3FFF, 0xBFFF][..])];
    let significand = prop_oneof![any::<u64>(), any::<u64>().prop_map(|bits| bits | 1 << 63), prop::sample::select(&[0u64, 1, 1 << 62, 1 << 63, 3 << 62, u64::MAX][..])];
    (exponent, significand).prop_map(|(sign_exponent, significand)| F80 { significand, sign_exponent })
}

/// 正規化数で、偏りのない指数の絶対値が `reach` を超えないもの。
fn normal(reach: u16) -> impl Strategy<Value = F80> {
    let significand = prop_oneof![any::<u64>(), any::<u64>().prop_map(|bits| bits & !0x7FF), any::<u64>().prop_map(|bits| bits & !0x7FF | 0x400), any::<u64>().prop_map(|bits| bits & !0xFF_FFFF_FFFF | 0x80_0000_0000)];
    let exponents = 0x3FFFu16.saturating_sub(reach)..=0x3FFFu16.saturating_add(reach);
    (exponents, any::<bool>(), significand).prop_map(|(exponent, negative, bits)| F80 { significand: bits | 1 << 63, sign_exponent: exponent | if negative { 0x8000 } else { 0 } })
}

/// NaN と無限大と 0 と非正規化数に寄せた倍精度の値。
fn double() -> impl Strategy<Value = f64> {
    let special = prop::sample::select(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, 1.0, f64::MIN_POSITIVE, f64::from_bits(1)]);
    prop_oneof![4 => any::<u64>().prop_map(f64::from_bits), 1 => special]
}

fn cpu() -> impl Strategy<Value = Cpu> {
    (prop::array::uniform8(any::<u32>()), any::<u32>()).prop_map(|(values, flags)| {
        let mut cpu = Cpu::new(0);
        for (reg, value) in Reg::ALL.into_iter().zip(values) {
            cpu.set_reg(reg, value);
        }
        cpu.flags = Flags::from_bits(flags);
        cpu
    })
}

fn fpu() -> impl Strategy<Value = Fpu> {
    (prop::array::uniform8(f80()), any::<u8>(), any::<u8>(), any::<u16>(), any::<u16>(), any::<u32>()).prop_map(|(regs, empty, top, status, control, last_ip)| {
        let mut fpu = Fpu::INIT;
        fpu.set_parts(Parts { regs, empty, top, status, control, last_ip });
        fpu
    })
}

/// 絶対値の大きさ (指数、仮数)。正規化数・0・無限大では、組の大小が値の大小になる。
const fn magnitude(value: F80) -> (u16, u64) {
    (value.exponent(), value.significand)
}

/// 倍精度か単精度のビットを 80 ビットの値にしたもの (正確)。
fn widened(size: Size, bits: u64) -> F80 {
    match size {
        Size::Single => F80::from_f32_bits(low32(bits)).value,
        Size::Double => F80::from_f64_bits(bits).value,
    }
}

const fn sign_of(size: Size) -> u64 {
    match size {
        Size::Single => 1 << 31,
        Size::Double => 1 << 63,
    }
}

/// 無限大の (符号の無い) ビット。
const fn infinity(size: Size) -> u64 {
    match size {
        Size::Single => 0x7F80_0000,
        Size::Double => 0x7FF0 << 48,
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, ..ProptestConfig::default() })]

    /// レジスタの一部を書くと、その部分だけが値の下のビットになり、他の部分と他のレジスタは変わらない。
    #[test]
    fn a_part_is_written_alone(before in cpu(), width in prop::sample::select(&WIDTHS[..]), bits in 0..8u8, value in word()) {
        let at = RegRef::from_bits(width, bits);
        let mut after = before;
        after.set_part(at, value);
        prop_assert_eq!(after.part(at), value & width.mask());
        let written = match at.part {
            Part::Low8 => 0xFF,
            Part::High8 => 0xFF00,
            Part::Low16 => 0xFFFF,
            Part::Full => u32::MAX,
        };
        for reg in Reg::ALL {
            let kept = if reg == at.reg { !written } else { u32::MAX };
            prop_assert_eq!(after.reg(reg) & kept, before.reg(reg) & kept);
        }
        // 積の上の半分は、8 ビットなら下の半分のすぐ上、他は EDX。
        let high = RegRef::accumulator_high(width);
        after.set_part(RegRef::accumulator(width), 0);
        after.set_part(high, value);
        prop_assert_eq!(after.part(RegRef::accumulator(width)), 0);
        prop_assert_eq!(after.part(high), value & width.mask());
        prop_assert_eq!(high.reg == Reg::Eax, width == Width::W8);
        prop_assert!(high.reg == Reg::Eax || high.reg == Reg::Edx);
    }

    /// 積んだフラグは RF と VM だけを隠す。16 ビットで戻す値は、下の 16 ビットだけを替える。
    #[test]
    fn flags_survive_a_push(bits in any::<u32>(), value in any::<u32>()) {
        let flags = Flags::from_bits(bits);
        prop_assert_eq!(flags.pushed(), flags.bits() & !0x3_0000);
        prop_assert_eq!(flags.word_popped(value) >> 16, flags.bits() >> 16);
        prop_assert_eq!(flags.word_popped(value) & 0xFFFF, value & 0xFFFF);
        prop_assert_eq!(flags.popped(flags.pushed()), flags);
    }

    /// 比べた後の条件は、符号の無い大小・符号つきの大小・等しさ・答えの符号・桁あふれ・下のバイトの 1 の数の偶奇。
    #[test]
    fn conditions_read_a_comparison(width in prop::sample::select(&WIDTHS[..]), a in word(), b in prop_oneof![4 => word(), 1 => Just(0)], same in any::<bool>(), other in any::<u32>()) {
        let a = a & width.mask();
        let b = if same { a } else { b & width.mask() };
        let (result, update) = sub(width, Operands { a, b }, false);
        let flags = update.apply(Flags::from_bits(other));
        let (x, y) = (width.sign_extend(a).cast_signed(), width.sign_extend(b).cast_signed());
        let exact = i64::from(x).saturating_sub(i64::from(y));
        let expected = [
            exact != i64::from(width.sign_extend(result).cast_signed()),
            a < b,
            a == b,
            a <= b,
            result & width.sign() != 0,
            (result & 0xFF).count_ones() & 1 == 0,
            x < y,
            x <= y,
        ];
        for (number, holds) in (0..16u8).step_by(2).zip(expected) {
            prop_assert_eq!(Cond::from_bits(number).holds(flags), holds, "{}", number);
            prop_assert_eq!(Cond::from_bits(number | 1).holds(flags), !holds, "{}", number | 1);
        }
    }

    /// ビットを調べる命令は、ビットを CF に置き、ZF を変えない。
    #[test]
    fn a_tested_bit_lands_in_the_carry(bit in any::<bool>(), before in any::<u32>()) {
        let before = Flags::from_bits(before);
        let update = bit_test(bit);
        let after = update.apply(before);
        prop_assert_eq!(after.any(Flags::CF), bit);
        prop_assert_eq!(after.any(Flags::ZF), before.any(Flags::ZF));
        prop_assert_eq!(update.undefined(), Flags::OF | Flags::SF | Flags::AF | Flags::PF);
        prop_assert_eq!((after.bits() ^ before.bits()) & !Flags::STATUS, 0);
    }

    /// セレクタの書き込みは一つのレジスタだけを替え、FS と GS だけが基底を持つ。空の判定は番号と表の違いを除いた値が 0 か。
    #[test]
    fn a_selector_is_written_alone(sreg in prop::sample::select(&SegReg::ALL[..]), selector in prop_oneof![0..8u16, any::<u16>()], base in any::<u32>()) {
        let before = Cpu::new(0);
        let mut after = before;
        after.set_segment(sreg, selector, base);
        for other in SegReg::ALL {
            prop_assert_eq!(after.selectors.get(other), if other == sreg { selector } else { before.selectors.get(other) });
        }
        prop_assert_eq!(after.fs_base, if sreg == SegReg::Fs { base } else { before.fs_base });
        prop_assert_eq!(after.gs_base, if sreg == SegReg::Gs { base } else { before.gs_base });

        let mut alone = Selectors::WINDOWS;
        alone.set(sreg, selector);
        prop_assert_eq!(is_empty(selector), selector & !3 == 0);
        prop_assert!(!alone.empty().hit(Seg::Flat));
        prop_assert_eq!(alone.empty().hit(Seg::Fs), sreg == SegReg::Fs && is_empty(selector));
        prop_assert_eq!(alone.empty().hit(Seg::Gs), sreg == SegReg::Gs && is_empty(selector));

        let old = Segments::all(Segment::real(0x1234));
        let mut segments = old;
        segments.set(sreg, Segment::real(selector));
        for other in SegReg::ALL {
            prop_assert_eq!(*segments.get(other), if other == sreg { Segment::real(selector) } else { *old.get(other) });
        }
    }

    /// CPUID の表の外の番号は、基本の最大の番号の表になる。名前は三つの番号に 16 バイトずつ並ぶ。
    #[test]
    fn cpuid_leaves_outside_the_table_read_the_last_basic_one(number in prop_oneof![any::<u32>(), 0..4u32, 0x8000_0000..0x8000_0008u32]) {
        let row = leaf(number);
        let bytes = row.map(u32::to_le_bytes);
        match number {
            0x8000_0000 => prop_assert_eq!(row, [0x8000_0004, 0, 0, 0]),
            0x8000_0001 => prop_assert_eq!(row, [0; 4]),
            0x8000_0002..=0x8000_0004 => {
                let skipped = usize::from(number.to_le_bytes()[0]).saturating_sub(2) << 4;
                let expected: Vec<u8> = NAME.iter().copied().skip(skipped).take(16).collect();
                prop_assert_eq!(bytes.concat(), expected);
            }
            0 => {
                prop_assert_eq!(row[0], 1);
                prop_assert_eq!([bytes[1], bytes[3], bytes[2]].concat(), b"sake-cpu x86".to_vec());
            }
            _ => prop_assert_eq!(row, leaf(1)),
        }
        // SSE2 を名乗る CPU は、SSE と MMX と FXSAVE も名乗る。
        let [_, _, _, features] = leaf(1);
        prop_assert_eq!(features & 0x0780_0000, 0x0780_0000);
    }
}
