//! SSSE3・SSE4.1 の整数の命令の計算の性質 (実 CPU との突き合わせは checks/x86-oracle)。

use proptest::prelude::*;
use sake_cpu::sse::extended::test_bits;
use sake_cpu::Operands;
use sake_cpu::Flags;
use sake_cpu::f80::Rounding;
use sake_cpu::ieee::{self, Size};
use sake_cpu::inst::sse::{Binary, Blend, Choice, Extended, Float, Lanes};
use sake_cpu::sse::Mxcsr;

proptest! {
    /// 即値で欄を選ぶ命令の各バイトは、選ばれた側の同じ位置のバイト。
    #[test]
    fn blends_take_each_lane_from_one_operand(first in any::<u128>(), second in any::<u128>(), select in any::<u8>()) {
        for (blend, bytes) in [(Blend::Words, 2), (Blend::Singles, 4), (Blend::Doubles, 8)] {
            let value = Extended::Blend(blend, select).apply(Operands { a: first, b: second }).to_le_bytes();
            for (at, byte) in value.iter().enumerate() {
                let chosen = if (select >> (at / bytes)) & 1 == 0 { first } else { second };
                prop_assert_eq!(*byte, chosen.to_le_bytes()[at]);
            }
        }
    }

    /// PALIGNR は、二つ目を下、一つ目を上に並べた 32 バイトの、即値の位置からの 16 バイト (外は 0)。
    #[test]
    fn alignment_reads_the_joined_operands(first in any::<u128>(), second in any::<u128>(), by in 0u8..40) {
        let mut joined = [0u8; 64];
        joined[..16].copy_from_slice(&second.to_le_bytes());
        joined[16..32].copy_from_slice(&first.to_le_bytes());
        let value = Extended::AlignRight(by).apply(Operands { a: first, b: second }).to_le_bytes();
        prop_assert_eq!(value.as_slice(), &joined[usize::from(by)..usize::from(by) + 16]);
    }

    /// PTEST は ZF と CF だけを立て、他の状態のフラグを下ろす。
    #[test]
    fn testing_bits_sets_only_zero_and_carry(first in any::<u128>(), second in any::<u128>(), flags in any::<u32>()) {
        for first in [first, 0, second, !second] {
            let after = test_bits(Operands { a: first, b: second }).apply(Flags::from_bits(flags)).bits();
            prop_assert_eq!(after & Flags::ZF != 0, first & second == 0);
            prop_assert_eq!(after & Flags::CF != 0, second & !first == 0);
            prop_assert_eq!(after & (Flags::OF | Flags::SF | Flags::AF | Flags::PF), 0);
        }
    }

    /// 符号で選ぶ命令の各バイトは、覆いの欄の最上位のビットの立つ側から来る。
    #[test]
    fn blends_by_sign_follow_the_mask(first in any::<u128>(), second in any::<u128>(), mask in any::<u128>()) {
        for (choice, bytes) in [(Choice::Bytes, 1), (Choice::Singles, 4), (Choice::Doubles, 8)] {
            let value = choice.by_sign(Operands { a: first, b: second }, mask).to_le_bytes();
            for (at, byte) in value.iter().enumerate() {
                let top = mask.to_le_bytes()[at / bytes * bytes + bytes - 1];
                let chosen = if top & 0x80 == 0 { first } else { second };
                prop_assert_eq!(*byte, chosen.to_le_bytes()[at]);
            }
        }
    }

    /// 整数の値への丸めは、NaN でない倍精度ではホストの丸めと同じ値で、値が変わるときだけ不正確。
    #[test]
    fn rounding_to_integral_values_matches_the_host(bits in any::<u64>(), scale in 0u32..40) {
        // 任意のビットに加え、小さい整数のビット (非正規化数か NaN) と、八分の一の刻みの小さい値。
        let eighths = f64::from(u32::try_from(bits >> 32).unwrap_or(0).unbounded_shr(scale)) / 8.0;
        for bits in [bits, bits.cast_signed().unbounded_shr(scale).cast_unsigned(), eighths.to_bits(), (-eighths).to_bits()] {
            let value = f64::from_bits(bits);
            if value.is_nan() {
                continue;
            }
            for (rounding, host) in [(Rounding::Nearest, value.round_ties_even()), (Rounding::Down, value.floor()), (Rounding::Up, value.ceil()), (Rounding::Zero, value.trunc())] {
                let result = ieee::integral(Size::Double, bits, rounding, false);
                prop_assert_eq!(result.bits, host.to_bits());
                prop_assert_eq!(result.raised.bits() != 0, host != value);
            }
        }
    }

    /// DPPS は、小さい整数の単精度ではホストの (a0 b0 + a1 b1) + (a2 b2 + a3 b3) を、即値の下の 4 ビットの欄に置く。
    #[test]
    fn dot_products_match_the_host(first in any::<[i16; 4]>(), second in any::<[i16; 4]>(), control in any::<u8>()) {
        let packed = |values: [i16; 4]| (0..4).fold(0u128, |all, at| all | u128::from(f32::from(values[at]).to_bits()) << (at * 32));
        let term = |at: usize| if control & (16 << at) == 0 { 0.0 } else { f32::from(first[at]) * f32::from(second[at]) };
        let total = (term(0) + term(1)) + (term(2) + term(3));
        let mut mxcsr = Mxcsr::INIT;
        let value = mxcsr.dot_product(Size::Single, Operands { a: packed(first), b: packed(second) }, control);
        let expected = (0..4).fold(0u128, |all, at| all | u128::from(if control & (1 << at) == 0 { 0 } else { total.to_bits() }) << (at * 32));
        prop_assert_eq!(value, Ok(expected));
    }

    /// 全ての例外を隠すとき、二つの半分をまとめた演算は、半分ずつの演算を続けたものと同じ値とフラグになる。
    #[test]
    fn halves_together_match_one_half_at_a_time(a in any::<[u128; 2]>(), b in any::<[u128; 2]>(), which in 0usize..6, double in any::<bool>()) {
        let op = [Float::Add, Float::Sub, Float::Mul, Float::Div, Float::Min, Float::Sqrt][which];
        let lanes = if double { Lanes::Pd } else { Lanes::Ps };
        let (low, high) = (Operands { a: a[0], b: b[0] }, Operands { a: a[1], b: b[1] });
        let (mut together, mut apart) = (Mxcsr::INIT, Mxcsr::INIT);
        let joined = together.float_halves(op, lanes, low, high);
        let first = apart.binary(Binary::Float(op, lanes), low);
        let second = apart.binary(Binary::Float(op, lanes), high);
        prop_assert_eq!(joined, first.and_then(|low| second.map(|high| (low, high))));
        prop_assert_eq!(together, apart);
    }
}
