//! 繰り返さない文字列命令 (MOVS・CMPS・STOS・LODS・SCAS) の持ち上げ: 全ての幅・番地の幅・向き・セグメントで、読み書きの
//! 失敗と巡回する番地を含めて参照実行器と等しい。

use sake_cpu::exec::BlockLimit;
use sake_cpu::{Flags, Reg};
use sake_ssa::ir::Effect;
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use super::harness::{CODE, Case, DATA, Ram, Rng, compare};

/// 文字列命令の一バイト目 (幅がバイトのもの。奇数はその次の番号)。
const OPCODES: [u8; 5] = [0xA4, 0xA6, 0xAA, 0xAC, 0xAE];

/// 接頭辞の組: 無し、16 ビットの幅、16 ビットの番地、FS、両方。
const PREFIXES: [&[u8]; 5] = [&[], &[0x66], &[0x67], &[0x64], &[0x66, 0x67]];

/// 命令 `code` 一つの場合。`esi`・`edi` は番地、`down` は DF。
fn one(rng: &mut Rng, code: &[u8], esi: u32, edi: u32, down: bool) -> Case {
    let mut ram = Ram::new(false);
    ram.code_mut().fill(0xF4);
    ram.randomize_data(rng);
    ram.bytes[..code.len()].copy_from_slice(code);
    let mut cpu = sake_harness::entry(rng, false, false);
    cpu.set_reg(Reg::Esi, esi);
    cpu.set_reg(Reg::Edi, edi);
    // SCAS は等しい場合も通す。
    if rng.chance() && let Some(at) = edi.checked_sub(CODE).and_then(|at| usize::try_from(at).ok()) && let Some(bytes) = ram.bytes.get(at..).and_then(|rest| rest.first_chunk::<4>()) {
        cpu.set_reg(Reg::Eax, u32::from_le_bytes(*bytes));
    }
    cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: Flags::DF, value: if down { Flags::DF } else { 0 } });
    Case { ram, cpu }
}

/// 全ての命令・幅・接頭辞・向きを、データの中・データの終わりを跨ぐ所・頁の無い所・番地の巡回する所の組で比べる。
/// 読み書きが起きる場合も失敗する場合も現れる。
#[test]
fn lifted_string_instructions_match_the_reference() {
    let mut rng = Rng::new(0x57F1);
    let ram = Ram::new(false);
    let end = CODE.wrapping_add(u32::try_from(ram.bytes.len()).unwrap());
    let places = [DATA + 0x40, DATA + 0x43, end.wrapping_sub(1), end.wrapping_sub(2), 0, u32::MAX, u32::MAX - 1, (DATA & 0xFFFF) | 0x7FFF_0000];
    for prefix in PREFIXES {
        for opcode in OPCODES {
            for wide in 0..2u8 {
                let code = [prefix, &[opcode | wide]].concat();
                for down in [false, true] {
                    for esi in places {
                        for edi in places {
                            let case = one(&mut rng, &code, esi, edi, down);
                            let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
                            assert_eq!(block.steps.len(), 1, "{code:02X?}");
                            assert!(block.well_formed(), "{code:02X?}");
                            for block in [simplify(&block), block] {
                                compare(&block, &case).unwrap_or_else(|error| panic!("{code:02X?} ESI {esi:x} EDI {edi:x} DF {down}: {error}"));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 続けて並べた文字列命令 (前の命令の進めた番地を次が使う) も参照実行器と等しく、REP・REPNE つきの命令の前で終わる。
#[test]
fn a_run_of_string_instructions_stops_before_a_repeated_one() {
    for seed in 0..3000u64 {
        let mut rng = Rng::new(seed);
        let count = usize::try_from(rng.below(6)).unwrap().wrapping_add(1);
        let mut code: Vec<u8> = (0..count).map(|_| rng.pick(&OPCODES).unwrap() | (rng.byte() & 1)).collect();
        code.extend([if rng.chance() { 0xF3 } else { 0xF2 }, rng.pick(&OPCODES).unwrap()]);
        let near = |rng: &mut Rng| u32::try_from(rng.below(0x80)).unwrap().wrapping_add(DATA + 0x20);
        let (esi, edi, down) = (near(&mut rng), near(&mut rng), rng.chance());
        let case = one(&mut rng, &code, esi, edi, down);
        let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
        assert_eq!(block.steps.len(), count, "{code:02X?}");
        for block in [simplify(&block), block] {
            compare(&block, &case).unwrap_or_else(|error| panic!("種 {seed} {code:02X?}: {error}"));
        }
    }
}

/// 読み書きの数は命令の表のとおり: MOVS は読んで書き、CMPS は二度読み、STOS は書くだけ、LODS と SCAS は読むだけ。
#[test]
fn string_instructions_touch_memory_only_as_often_as_the_cpu() {
    for (opcode, loads, stores) in [(0xA5u8, 1usize, 1usize), (0xA7, 2, 0), (0xAB, 0, 1), (0xAD, 1, 0), (0xAF, 1, 0)] {
        let mut ram = Ram::new(false);
        ram.code_mut().fill(0xF4);
        ram.bytes[0] = opcode;
        let block = lift(&mut ram, CODE, None, BlockLimit::MAX);
        let count = |want: fn(&Effect) -> bool| block.effects.iter().filter(|effect| want(effect)).count();
        assert_eq!((count(|effect| matches!(effect, Effect::Load { .. })), count(|effect| matches!(effect, Effect::Store { .. }))), (loads, stores), "{opcode:02X}");
    }
}
