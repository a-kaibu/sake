//! 最適化の段の MMX: 持ち上げる命令の全ての形を Wasm の v128 で計算し、参照実行器と同じ値になる。x87 の値を持つ入口、
//! 書けない番地、EMMS の後の入口は、同じ状態で抜ける。

use sake_cpu::decode::decode;
use sake_cpu::inst::Op;
use sake_harness::Rng;
use sake_ssa::ir::LiftedMmx;

use super::harness::{CODE, DATA, compare_case, conversion_case, eager, mmx_only_case};
use super::tier::ram_matches;
use super::x87::entry;

/// MMX の命令の列 (飽和・符号・シフトの量の境の値、x87 の値を持つ入口、待っている例外、EMMS、頁とメモリの終わりを跨ぐ
/// アクセスを含み、先頭へ戻って何周もする) を最適化の段で走らせても、参照実行器と止まり方・命令の数・x87 の状態 (80 ビットの
/// レジスタ・TOP・空きの印・状態語)・XMM・メモリまで等しい。
#[test]
fn mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier() {
    let mut total = sake_meter::jit::Stats::default();
    for seed in 0..4000u64 {
        let mut translator = eager();
        let count = 1usize.wrapping_add(usize::try_from(seed % 12).unwrap());
        compare_case(seed, mmx_only_case(seed, count), &mut translator).unwrap();
        compare_case(seed, mmx_only_case(seed, count), &mut translator).unwrap();
        let stats = translator.stats();
        total.optimized = total.optimized.wrapping_add(stats.optimized);
        total.optimized_steps = total.optimized_steps.wrapping_add(stats.optimized_steps);
    }
    assert!(total.optimized > 2000, "最適化の段へ上げたブロックが {} 個", total.optimized);
    assert!(total.optimized_steps > 100_000, "最適化の段が実行した命令が {} 個", total.optimized_steps);
}

/// MMX と XMM の間の変換の列を最適化の段で走らせても、参照実行器と止まり方・命令の数・x87 の状態・XMM・MXCSR・
/// メモリまで等しい。
#[test]
fn conversions_run_the_same_as_the_reference_between_mmx_and_xmm() {
    let mut optimized = 0;
    for seed in 0..4000u64 {
        let mut translator = eager();
        let count = 1usize.wrapping_add(usize::try_from(seed % 8).unwrap());
        compare_case(seed, conversion_case(seed, count), &mut translator).unwrap();
        compare_case(seed, conversion_case(seed, count), &mut translator).unwrap();
        optimized += translator.stats().optimized_steps;
    }
    assert!(optimized > 10_000, "最適化の段が実行した命令が {optimized} 個");
}

/// 隠した既定の MXCSR (PE は立っている) と範囲の中の値では、VBB の動画の復号の並び (CVTPI2PS xmm, m64・CVTTPS2PI
/// mm, xmm・CVTPS2PI) を参照実行器へ抜けずに module の中で計算する。
#[test]
fn conversions_between_mmx_and_xmm_stay_in_the_module() {
    // cvtpi2ps xmm1, [esp-8]; cvttps2pi mm0, xmm1; cvtps2pi mm1, [esp-16]
    let body = [0x0F, 0x2A, 0x4C, 0x24, 0xF8, 0x0F, 0x2C, 0xC1, 0x0F, 0x2D, 0x4C, 0x24, 0xF0];
    let ints = 0xFFFF_FFFD_0000_0007u64;
    let singles = u64::from(2.5f32.to_bits()) | (u64::from((-7.75f32).to_bits()) << 32);
    let (ram, mut cpu) = entry(&body, &[(8, &ints.to_le_bytes()), (16, &singles.to_le_bytes())], &[], 0x027F, 0x20);
    cpu.sse.set_mxcsr(0x1FA0).unwrap();
    cpu.sse.set_xmm(1, u128::MAX);
    let stats = ram_matches(&ram, cpu, 200).stats();
    assert!(stats.optimized_steps > 300 && stats.fallbacks.inside < 6, "{stats:?}");
}

/// MMX の値 (レジスタの組とメモリ) の境の値。
const VALUES: [u64; 7] = [0x8000_7FFF_0001_FFFF, 0x80FF_7F01_0080_00FF, 0x0102_0304_0506_0708, 7, 15, 40, 64];

/// 持ち上げる MMX の命令の全ての形 (接頭辞の無い 0F xx の、相手が MM・32 ビットのレジスタか `[ESP - 8]`) と、レジスタを読む形。
fn lifted_encodings() -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    for opcode in 0x60..=0xFEu8 {
        for modrm in [&[0xCAu8][..], &[0x4C, 0x24, 0xF8], &[0xD2], &[0xE2], &[0xF2]] {
            let mut bytes = vec![0x0F, opcode];
            bytes.extend(modrm);
            bytes.push(0x1B);
            let Ok(inst) = decode(&bytes, CODE) else { continue };
            let Op::Mmx(op) = inst.op else { continue };
            if LiftedMmx::new(op).is_some() {
                bytes.truncate(usize::from(inst.len));
                found.push(bytes);
            }
        }
    }
    found
}

/// 持ち上げる MMX の命令は、どの形も最適化の段が module の中で計算し (参照実行器へ抜けない)、境の値で参照実行器と等しい。
#[test]
fn every_mmx_instruction_is_computed_in_the_optimizing_tier() {
    let encodings = lifted_encodings();
    assert!(encodings.len() > 120, "持ち上げる形が {} 個しか無い", encodings.len());
    for body in encodings {
        for first in VALUES {
            for second in VALUES {
                let (ram, mut cpu) = entry(&body, &[(8, &second.to_le_bytes())], &[], 0x027F, 0x20);
                for (reg, value) in (0u8..).zip([!first, first, second, second, first, second, first, !second]) {
                    cpu.fpu.enter_mmx().set(reg, value);
                }
                // MOVD・PINSRW の読むレジスタ。
                cpu.set_reg(sake_cpu::Reg::Edx, sake_cpu::alu::low32(second));
                let stats = ram_matches(&ram, cpu, 40).stats();
                assert!(stats.optimized_steps > 60 && stats.fallbacks.inside < 6, "{body:02X?} {first:x} {second:x}: {stats:?}");
            }
        }
    }
}

/// 即値のシフトは、欄の幅の手前・ちょうど・越える量で参照実行器と等しい。
#[test]
fn mmx_immediate_shifts_match_at_the_lane_widths() {
    for (opcode, modrm) in [(0x71u8, [0xD1u8, 0xE1, 0xF1]), (0x72, [0xD1, 0xE1, 0xF1]), (0x73, [0xD1, 0xD1, 0xF1])] {
        for modrm in modrm {
            for count in [0u8, 1, 15, 16, 31, 32, 63, 64, 255] {
                let (ram, mut cpu) = entry(&[0x0F, opcode, modrm, count], &[], &[], 0x027F, 0x20);
                cpu.fpu.enter_mmx().set(1, 0x8765_4321_9ABC_DEF0);
                let stats = ram_matches(&ram, cpu, 40).stats();
                assert!(stats.fallbacks.inside < 6, "{opcode:02X} {modrm:02X} {count}: {stats:?}");
            }
        }
    }
}

/// 入口の形が前提と違うとき: 倍精度で置いた x87 のレジスタを読む MMX の命令、TOP が 0 でない入口の最初の MOVQ m64, mm が
/// 書けない番地で止まるとき (TOP だけが 0 になる)、待っている例外、何度も EMMS を通る周は、どの実行量でも参照実行器と等しい。
#[test]
fn mmx_entries_that_break_the_assumptions_match_the_reference() {
    let mut rng = Rng::new(0x3D);
    // paddw mm0,mm1
    let read = [0x0Fu8, 0xFD, 0xC1];
    // movq [eax],mm0 (EAX は書けない番地か、書ける番地)
    let store = [0x0Fu8, 0x7F, 0x00];
    // movq [esp-8],mm0; paddw mm0,mm1; emms
    let emptied = [0x0Fu8, 0x7F, 0x44, 0x24, 0xF8, 0x0F, 0xFD, 0xC1, 0x0F, 0x77];
    for body in [&read[..], &store[..], &emptied[..]] {
        for address in [0u32, DATA] {
            for (control, status) in [(0x027F_u16, 0x20u16), (0x025F, 0x20)] {
                for depth in [0usize, 1, 3] {
                    let stack: Vec<f64> = (0..depth).map(|_| f64::from(rng.word())).collect();
                    let (ram, mut cpu) = entry(body, &[], &stack, control, status);
                    cpu.set_reg(sake_cpu::Reg::Eax, address);
                    for budget in 1..20 {
                        ram_matches(&ram, cpu, budget);
                    }
                }
            }
        }
    }
}

/// 画素の周 (埋める・混ぜる・広げて足して詰める) は最適化の段の module の中で回り続け、参照実行器と等しい。
#[test]
fn mmx_loops_stay_in_the_optimizing_tier() {
    // movq [edi], mm0; add ecx, 8
    let fill: &[u8] = &[0x0F, 0x7F, 0x07, 0x83, 0xC1, 0x08];
    // movq mm1, [esi]; por mm1, mm0; movq [edi], mm1
    let mix: &[u8] = &[0x0F, 0x6F, 0x0E, 0x0F, 0xEB, 0xC8, 0x0F, 0x7F, 0x0F];
    // pxor mm7, mm7; movd mm1, [esi]; punpcklbw mm1, mm7; paddw mm1, mm2; psrlw mm1, 1; packuswb mm1, mm1; movd eax, mm1; emms
    let blend: &[u8] = &[0x0F, 0xEF, 0xFF, 0x0F, 0x6E, 0x0E, 0x0F, 0x60, 0xCF, 0x0F, 0xFD, 0xCA, 0x0F, 0x71, 0xD1, 0x01, 0x0F, 0x67, 0xC9, 0x0F, 0x7E, 0xC8, 0x0F, 0x77];
    for body in [fill, mix, blend] {
        let (ram, mut cpu) = entry(body, &[], &[], 0x027F, 0x20);
        for reg in [sake_cpu::Reg::Esi, sake_cpu::Reg::Edi] {
            cpu.set_reg(reg, DATA.checked_add(0x800).unwrap());
        }
        for reg in 0..8u8 {
            cpu.fpu.enter_mmx().set(reg, u64::from(reg).wrapping_mul(0x0102_0304_0506_0708));
        }
        let stats = ram_matches(&ram, cpu, 300).stats();
        assert!(stats.optimized_steps > 550 && stats.fallbacks.inside < 10, "{body:02X?}: {stats:?}");
    }
}

/// 自分どうしの計算で値の決まる MM (PXOR mm, mm など) は読まない: そのレジスタに最適化の段が倍精度のビットで置いた x87 の値が
/// 残っていても、最初の一度に抜けない。値を読む POR mm, mm だけが一回多く抜ける。
#[test]
fn mmx_registers_cleared_by_themselves_are_not_read() {
    // TOP を 4 にして fld1 (R3 へ積む) の後に、別のブロックの MMX の周。
    let exits = |opcode: u8| {
        let mut code = vec![0xD9, 0xE8];
        code.extend(sake_harness::looping(vec![0x0F, opcode, 0xDB]));
        let (mut ram, mut cpu) = entry(&[], &[], &[], 0x027F, 0x20);
        ram.bytes[..code.len()].copy_from_slice(&code);
        let mut parts = cpu.fpu.parts();
        parts.top = 4;
        cpu.fpu.set_parts(parts);
        ram_matches(&ram, cpu, 60).stats().fallbacks.inside
    };
    // PXOR・PANDN・PSUBB・PSUBSB・PSUBUSB・PCMPGTB・PCMPEQB
    let fixed = [0xEFu8, 0xDF, 0xF8, 0xE8, 0xD8, 0x64, 0x74].map(exits);
    let common = fixed[0];
    assert_eq!((fixed, exits(0xEB)), ([common; 7], common.checked_add(1).unwrap()));
}
