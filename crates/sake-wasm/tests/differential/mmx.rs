//! 最適化の段の MMX: 持ち上げる命令の全ての形を Wasm の v128 で計算し、参照実行器と同じ値になる。x87 の値を持つ入口、
//! 書けない番地、EMMS の後の入口は、同じ状態で抜ける。

use sake_cpu::decode::decode;
use sake_cpu::inst::Op;
use sake_harness::Rng;
use sake_ssa::ir::LiftedMmx;

use super::harness::{CODE, DATA, compare_case, eager, mmx_only_case};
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
