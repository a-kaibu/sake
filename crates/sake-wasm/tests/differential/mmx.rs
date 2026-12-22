//! MMX の命令の周が最適化の段の module の中に留まる (参照実行器へ抜けない) ことと、入口の確かめが抜けるべきときだけ抜けること。

use sake_cpu::Reg;
use sake_cpu::f80::F80;

use super::harness::{CODE, DATA, Ram};
use super::tier::ram_matches;

/// `body` に先頭へ戻る分岐を足し、MM`i` に `(i + 1) × 0x0102_0304_0506_0708` を置いた状態から 300 命令を、参照実行器と比べて
/// 二度走らせる。
fn looped(body: &[u8]) -> sake_meter::jit::Stats {
    let code = sake_harness::looping(body.to_vec());
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(&code);
    let mut cpu = sake_cpu::Cpu::new(CODE);
    for reg in [Reg::Esi, Reg::Edi, Reg::Esp] {
        cpu.set_reg(reg, DATA.checked_add(0x1000).unwrap());
    }
    let mut parts = cpu.fpu.parts();
    for (i, reg) in (1u64..).zip(&mut parts.regs) {
        *reg = F80 { significand: i.wrapping_mul(0x0102_0304_0506_0708), sign_exponent: 0xFFFF };
    }
    parts.empty = 0;
    cpu.fpu.set_parts(parts);
    ram_matches(&ram, cpu, 300).stats()
}

/// 周の殆どを最適化の段の module の中で回したか。
fn stayed(stats: &sake_meter::jit::Stats) -> bool {
    stats.optimized_steps > 550 && stats.fallbacks.inside < 10
}

/// 画素の周 (埋める・混ぜる・広げて足して詰める) は参照実行器へ抜けず、参照実行器と等しい。
#[test]
fn mmx_loops_stay_in_the_optimizing_tier() {
    // movq [edi], mm0; add ecx, 8
    let fill: &[u8] = &[0x0F, 0x7F, 0x07, 0x83, 0xC1, 0x08];
    // movq mm1, [esi]; por mm1, mm0; movq [edi], mm1
    let mix: &[u8] = &[0x0F, 0x6F, 0x0E, 0x0F, 0xEB, 0xC8, 0x0F, 0x7F, 0x0F];
    // pxor mm7, mm7; movd mm1, [esi]; punpcklbw mm1, mm7; paddw mm1, mm2; psrlw mm1, 1; packuswb mm1, mm1; movd eax, mm1; emms
    let blend: &[u8] = &[0x0F, 0xEF, 0xFF, 0x0F, 0x6E, 0x0E, 0x0F, 0x60, 0xCF, 0x0F, 0xFD, 0xCA, 0x0F, 0x71, 0xD1, 0x01, 0x0F, 0x67, 0xC9, 0x0F, 0x7E, 0xC8, 0x0F, 0x77];
    for body in [fill, mix, blend] {
        let stats = looped(body);
        assert!(stayed(&stats), "{body:02X?}: {stats:?}");
    }
}

/// 自分どうしの計算で値の決まる MM (PXOR mm, mm など) は読まない: そのレジスタに倍精度のビットで置いた x87 の値が残っていても
/// 抜けない。値を読む命令 (POR mm, mm) は、最初の一度だけ抜ける。
#[test]
fn mmx_registers_cleared_by_themselves_are_not_read() {
    // PXOR・PANDN・PSUBB・PSUBSB・PSUBUSB・PCMPGTB・PCMPEQB
    let fixed = [0xEFu8, 0xDF, 0xF8, 0xE8, 0xD8, 0x64, 0x74].map(|opcode| after_a_real(&[0x0F, opcode, 0xDB]));
    let read = after_a_real(&[0x0F, 0xEB, 0xDB]);
    // 列の最初の実行などで共通に抜ける回数との差。値を読む命令だけが、最初の一度に一回多く抜ける。
    let common = fixed[0];
    assert_eq!((fixed, read), ([common; 7], common.checked_add(1).unwrap()));
}

/// `body` の周を、fld1 で MM3 に重なるレジスタへ最適化の段が倍精度のビットで値を置いた直後に走らせて、途中で参照実行器へ
/// 抜けた回数。
fn after_a_real(body: &[u8]) -> u64 {
    // TOP を 4 にして fld1 (R3 へ積む) の後に、別のブロックの MMX の周。
    let mut code = vec![0xD9, 0xE8];
    code.extend(sake_harness::looping(body.to_vec()));
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(&code);
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x1000).unwrap());
    cpu.fpu.set_control(0x027F);
    cpu.fpu.set_status_bits(0x20, 0x20);
    let mut parts = cpu.fpu.parts();
    parts.top = 4;
    cpu.fpu.set_parts(parts);
    ram_matches(&ram, cpu, 60).stats().fallbacks.inside
}
