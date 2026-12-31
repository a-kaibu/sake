//! Arm64 の整数の SIMD の命令の持ち上げが、値も QC も参照実行器 (sake-arm64) と一致する。

use proptest::prelude::*;

use sake_arm64::exec::step;
use sake_arm64::{Cpu, Vreg};
use sake_cpu::exec::BlockLimit;
use sake_harness::wide::CODE;
use sake_ssa::eval::wide::eval_watched;
use sake_ssa::simplify::simplify;

use super::arm64::{block, program};

/// `n` の 32 ビットの欄の指数を、`exponent` の下位の 3 ビットで選ぶ端の値の近くにする。
fn edges(n: u128, exponent: u32) -> u128 {
    let choices = [0u32, 1, 2, 126, 127, 252, 253, 255];
    let chosen = choices.into_iter().cycle().nth(usize::try_from(exponent).unwrap_or_default()).unwrap_or_default();
    (0..4u32).map(|at| at.wrapping_mul(32)).fold(0, |whole, at| {
        let word = u32::try_from(n.wrapping_shr(at) & u128::from(u32::MAX)).unwrap_or_default();
        whole | u128::from((word & 0x807F_FFFF) | chosen << 23).wrapping_shl(at)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ベクトルの CLZ・CLS・PMUL・PMULL の全ての幅の持ち上げは、簡約の後も参照実行器と同じ値になる。
    #[test]
    fn arm64_vector_bit_operations_match_the_reference(old in any::<u128>(), n in any::<u128>(), m in any::<u128>()) {
        // v0 へ、v1 (と v2) から。CLZ と CLS は B・H・S、PMUL は B、PMULL は B から H。Q のビットは両方。
        let counts = [0x2E20_4820u32, 0x0E20_4820].into_iter().flat_map(|word| (0..3).map(move |size| word | size << 22));
        let products = [0x2E22_9C20, 0x0E22_E020];
        for word in counts.chain(products).flat_map(|word| [word, word | 1 << 30]) {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            for (index, value) in [old, n, m].into_iter().enumerate() {
                cpu.set_vector(Vreg::new(u8::try_from(index).unwrap()), value);
            }
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
    }

    /// レジスタで量を決めるシフトの全ての種類と幅の持ち上げは、値も QC も参照実行器と同じ。
    #[test]
    fn arm64_vector_shifts_by_register_match_the_reference(n in any::<u128>(), m in any::<u128>(), near in any::<bool>()) {
        // 量の多くが要素の幅の近くになるように、下位 8 ビットを -70 から 70 へ寄せた値も使う。
        let m = if near { u128::from_le_bytes(m.to_le_bytes().map(|byte| (byte % 141).wrapping_sub(70))) } else { m };
        // SSHL・SQSHL・SRSHL・SQRSHL の v0, v1, v2。U (bit 29) と Q (bit 30) と幅 (bit 22 と 23) を全て回し、後にスカラの形も。
        let vector = [0x0E22_4420u32, 0x0E22_4C20, 0x0E22_5420, 0x0E22_5C20].into_iter().flat_map(|word| (0..4).map(move |size| word | size << 22));
        let scalar = [0x5EE2_4420u32, 0x5E22_4C20, 0x5EE2_5420, 0x5E22_5C20];
        let words = vector.flat_map(|word| [word, word | 1 << 30]).chain(scalar).flat_map(|word| [word, word | 1 << 29]);
        for word in words {
            let ram = program(&[word]);
            if step(&mut Cpu::new(CODE), &mut ram.clone()).is_err() {
                continue;
            }
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            cpu.set_vector(Vreg::new(1), n);
            cpu.set_vector(Vreg::new(2), m);
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
    }

    /// 符号を混ぜた飽和の足し算 (SUQADD・USQADD) と整数の逆数の見積もり (URECPE・URSQRTE) の持ち上げは、値も QC も参照実行器と同じ。
    #[test]
    fn arm64_vector_mixed_adds_and_estimates_match_the_reference(old in any::<u128>(), n in any::<u128>(), edge in any::<bool>()) {
        // 飽和の境目に当たるように、バイトを端の値へ寄せた組も使う。
        let [old, n] = [old, n].map(|value| if edge { u128::from_le_bytes(value.to_le_bytes().map(|byte| [0, 1, 0x7F, 0x80, 0xFF][usize::from(byte % 5)])) } else { value });
        // SUQADD と USQADD (bit 29) の v0, v1 の全ての幅とスカラの形、URECPE と URSQRTE の .2s と .4s。
        let adds = (0..4).flat_map(|size| [0x0E20_3820u32, 0x4E20_3820, 0x5E20_3820].map(|word| word | size << 22)).flat_map(|word| [word, word | 1 << 29]);
        let estimates = [0x0EA1_C820, 0x4EA1_C820, 0x2EA1_C820, 0x6EA1_C820];
        let mut ran = Vec::new();
        for word in adds.chain(estimates) {
            let ram = program(&[word]);
            if step(&mut Cpu::new(CODE), &mut ram.clone()).is_err() {
                continue;
            }
            ran.push(word);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            cpu.set_vector(Vreg::new(0), old);
            cpu.set_vector(Vreg::new(1), n);
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
        // 予約の形 (64 ビットの要素の 8 バイトの形) の二つの他は全て動く。
        prop_assert_eq!(ran.len(), 26);
    }

    /// FRECPE・FRSQRTE・FRECPX の単精度と倍精度の全ての形の持ち上げは、ブロックの中で終わるなら参照実行器と同じ値になる。
    #[test]
    fn arm64_float_estimates_match_the_reference(n in any::<u128>(), exponent in 0u32..2048, near in any::<bool>()) {
        // 範囲の端に当たるように、各欄の指数を端の近くへ寄せた値も使う。
        let n = if near { edges(n, exponent) } else { n };
        // v0 へ v1 から: ベクトルの .2s・.4s・.2d とスカラの s・d。
        let vector = [0x0EA1_D820u32, 0x4EA1_D820, 0x4EE1_D820].into_iter().flat_map(|word| [word, word | 1 << 29]);
        let scalar = [0x5EA1_D820u32, 0x5EE1_D820].into_iter().flat_map(|word| [word, word | 1 << 29]);
        for word in vector.chain(scalar).chain([0x5EA1_F820, 0x5EE1_F820]) {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            cpu.set_vector(Vreg::new(1), n);
            let entry = cpu;
            let left = eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu;
            if left != entry {
                step(&mut cpu, &mut ram.clone()).unwrap();
                prop_assert_eq!(left, cpu, "{:#010x}", word);
            }
        }
    }
}
