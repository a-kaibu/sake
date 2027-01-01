//! Arm64 の整数の SIMD の命令の持ち上げが、値も QC も参照実行器 (sake-arm64) と一致する。

use proptest::prelude::*;

use sake_arm64::exec::step;
use sake_arm64::fp::{Control, Status};
use sake_arm64::{Cpu, Gpr, Index, Size, Vreg};
use sake_cpu::exec::BlockLimit;
use sake_harness::wide::CODE;
use sake_ssa::eval::wide::eval_watched;
use sake_ssa::simplify::simplify;

use super::arm64::{block, compare_register_steps, program};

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

    /// AES・SHA・PMULL (1Q) の全ての命令の持ち上げは、簡約の後も参照実行器と同じ値になる。
    #[test]
    fn arm64_crypto_matches_the_reference(d in any::<u128>(), n in any::<u128>(), m in any::<u128>()) {
        // v0 へ、v1 (と v2) から。
        let pairs = [0x4E28_4820u32, 0x4E28_5820, 0x4E28_6820, 0x4E28_7820, 0x5E28_0820, 0x5E28_1820, 0x5E28_2820];
        let triples = [0x5E02_0020u32, 0x5E02_1020, 0x5E02_2020, 0x5E02_3020, 0x5E02_4020, 0x5E02_5020, 0x5E02_6020, 0x0EE2_E020, 0x4EE2_E020];
        for word in pairs.into_iter().chain(triples) {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            for (index, value) in [d, n, m].into_iter().enumerate() {
                cpu.set_vector(Vreg::new(u8::try_from(index).unwrap()), value);
            }
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
    }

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

    /// FCVTXN (奇数へ丸める倍精度から単精度への変換) の持ち上げは、ブロックの中で終わるなら参照実行器と同じ値になる。
    #[test]
    fn arm64_float_narrowing_to_odd_matches_the_reference(old in any::<u128>(), n in any::<u128>(), low in any::<u64>(), at in 0u32..64, status in prop_oneof![Just(0u64), Just(0x10)]) {
        // 単精度の端 (最小の正規化数・1・有限の最大) の指数と、下位の 29 ビット (捨てる桁) が全て 0 の値にも当てる。
        let choices = [0x380u64, 0x381, 0x3FF, 0x47D, 0x47E, 0x47F];
        let exponent = choices.into_iter().cycle().nth(usize::try_from(at).unwrap_or_default()).unwrap_or_default();
        let fraction = if at & 8 == 0 { low & 0x000F_FFFF_FFFF_FFFF } else if at & 16 == 0 { 0x000F_FFFF_E000_0000 | low & 1 } else { low & 0x000F_FFFF_E000_0000 };
        let edge = u128::from(exponent.wrapping_shl(52) | fraction | (low & 1 << 63));
        let inside = u128::from(0x3FF0_0000_0000_0001u64);
        // .2s と 2 の番号の付く .4s、スカラ。
        for word in [0x2E61_6820u32, 0x6E61_6820, 0x7E61_6820] {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            for (value, must) in [(n, false), (edge | edge << 64, false), (inside | inside << 64, status != 0)] {
                let mut cpu = Cpu::new(CODE);
                cpu.status = Status::from_register(status);
                cpu.set_vector(Vreg::new(0), old);
                cpu.set_vector(Vreg::new(1), value);
                let entry = cpu;
                // 不正確の印が立っている前提のブロックと、まだ立っていない前提のブロックのどちらも。
                let left = eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu;
                prop_assert!(!must || left != entry, "{:#010x}", word);
                if left != entry {
                    step(&mut cpu, &mut ram.clone()).unwrap();
                    prop_assert_eq!(left, cpu, "{:#010x}", word);
                }
            }
        }
    }

    /// FPCR を書いた後の浮動小数点の命令は、書いた値を確かめ直す: ブロックが進んだ所まで、参照実行器と同じ状態になる。
    #[test]
    fn arm64_float_control_writes_match_the_reference(control in any::<u64>(), mode in 0u32..4, n in any::<u64>(), m in any::<u64>()) {
        // 全てのビット、既定の形、丸めの向きと 0 にする印だけ、DN だけ。
        let control = match mode { 0 => control, 1 => 0, 2 => control & 0x01C0_0000, _ => 0x0200_0000 };
        // fadd d0, d1, d2; msr fpcr, x1; fadd d3, d1, d2; mrs x2, fpcr
        let ram = program(&[0x1E62_2820, 0xD51B_4401, 0x1E62_2823, 0xD53B_4402]);
        let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::new(4).unwrap()));
        prop_assert_eq!(lifted.steps.len(), 4);
        let mut cpu = Cpu::new(CODE);
        cpu.status = Status::from_register(0x10);
        cpu.set(Gpr::X(Index::new(1).unwrap()), Size::X, control);
        cpu.set_vector(Vreg::new(1), u128::from(n));
        cpu.set_vector(Vreg::new(2), u128::from(m));
        let entry = cpu;
        let left = eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu;
        while cpu.pc != left.pc {
            step(&mut cpu, &mut ram.clone()).unwrap();
        }
        prop_assert_eq!(left, cpu);
        // 既定の形を書く列は、値が 0 どうしなら最後まで進む。
        let mut zeros = Cpu::new(CODE);
        zeros.status = Status::from_register(0x10);
        let reached = eval_watched(&lifted, &zeros, &mut ram.clone(), |_| false).unwrap().cpu.pc;
        prop_assert_eq!(reached, CODE.wrapping_add(16));
    }

    /// 半精度との変換 (FCVT・FCVTL・FCVTN) の持ち上げは、ブロックの中で終わるなら参照実行器と同じ値になる。
    #[test]
    fn arm64_half_conversions_match_the_reference(old in any::<u128>(), n in any::<u128>(), shape in any::<[(u8, u8, bool); 4]>(), status in prop_oneof![Just(0u64), Just(0x10)], alternative in prop::bool::weighted(0.1)) {
        // 半精度の端 (最小の正規化数・1・有限の最大) の指数で、落とす桁がちょうど半分かその隣の単精度と倍精度も使う。
        let edges = shape.map(|(exponent, tail, negative)| {
            let exponent = [112u64, 113, 127, 142, 143].into_iter().cycle().nth(usize::from(exponent)).unwrap_or_default();
            let tail = [0u64, 0x0FFF, 0x1000, 0x1001, 0x3000, 0x007F_E000, 0x007F_EFFF, 0x007F_F000].into_iter().cycle().nth(usize::from(tail)).unwrap_or_default();
            (exponent, tail, u64::from(negative))
        });
        let singles = edges.iter().zip([0u32, 32, 64, 96]).fold(0u128, |whole, (&(exponent, tail, negative), at)| whole | u128::from(negative << 31 | exponent << 23 | tail).wrapping_shl(at));
        let [(exponent, tail, negative), ..] = edges;
        let double = u128::from(negative << 63 | exponent.wrapping_add(896) << 52 | tail << 29);
        // 全ての欄が 1.5 の、半精度・単精度・倍精度の値。
        let (half, single, wide) = (0x3E00_3E00_3E00_3E00_3E00_3E00_3E00_3E00u128, 0x3FC0_0000_3FC0_0000_3FC0_0000_3FC0_0000u128, 0x3FF8_0000_0000_0000u128);
        // FCVT S,H・D,H・H,S・H,D と、FCVTL{2}・FCVTN{2} の .4h。
        let cases = [(0x1EE2_4020u32, half, n), (0x1EE2_C020, half, n), (0x1E23_C020, single, singles), (0x1E63_C020, wide, double), (0x0E21_7820, half, n), (0x4E21_7820, half, n), (0x0E21_6820, single, singles), (0x4E21_6820, single, singles)];
        for (word, inside, edge) in cases {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            for (value, must) in [(n, false), (edge, false), (inside, !alternative && status != 0)] {
                let mut cpu = Cpu::new(CODE);
                cpu.status = Status::from_register(status);
                cpu.control = Control::from_register(if alternative { 1 << 26 } else { 0 });
                cpu.set_vector(Vreg::new(0), old);
                cpu.set_vector(Vreg::new(1), value);
                let entry = cpu;
                let left = eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu;
                prop_assert!(!must || left != entry, "{:#010x}", word);
                if left != entry {
                    step(&mut cpu, &mut ram.clone()).unwrap();
                    prop_assert_eq!(left, cpu, "{:#010x}", word);
                }
            }
        }
    }
}

/// 半精度の全ての値を広げた答えは、信号を出す NaN でなければ抜けずに参照実行器と同じになる。
#[test]
fn every_half_value_widens_like_the_reference() {
    for word in [0x1EE2_4020u32, 0x1EE2_C020] {
        let ram = program(&[word]);
        let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
        for value in 0..=u16::MAX {
            let mut cpu = Cpu::new(CODE);
            cpu.set_vector(Vreg::new(1), u128::from(value));
            let entry = cpu;
            let left = eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu;
            let nan = (0x7C01..0x7E00).contains(&(value & 0x7FFF));
            assert_eq!(left == entry, nan, "{value:#06x}");
            if !nan {
                step(&mut cpu, &mut ram.clone()).unwrap();
                assert_eq!(left, cpu, "{value:#06x}");
            }
        }
    }
}

/// GPR から写した量でも、全ての下位バイトと幅で参照実行器の状態になる。
#[test]
fn arm64_uniform_vector_shifts_match_the_reference() {
    for size in 0..4u32 {
        let dup = 0x4E00_0C62 | 1u32.wrapping_shl(size).wrapping_shl(16);
        let shift = 0x4E22_4420 | size.wrapping_shl(22);
        for word in [shift, shift | 1 << 29] {
            let ram = program(&[dup, word, 0x1400_0001]);
            let raw = block(&mut ram.clone(), CODE, BlockLimit::MAX);
            assert_eq!(raw.steps.len(), 3);
            let small = simplify(&raw);
            for count in 0..=u8::MAX {
                let mut cpu = Cpu::new(CODE);
                cpu.set(Gpr::X(Index::new(3).unwrap()), Size::X, 0x8123_4567_89AB_CD00 | u64::from(count));
                cpu.set_vector(Vreg::new(1), 0x8000_0000_0000_0001_7FFF_FFFF_FFFF_FFFE);
                cpu.status = if count & 1 == 0 { Status::CLEAR } else { Status::SATURATED };
                compare_register_steps(cpu, &ram, 3, [&raw, &small], || format!("{word:#x} {count}"));
            }
        }
    }
}
