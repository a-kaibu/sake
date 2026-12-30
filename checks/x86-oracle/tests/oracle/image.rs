//! x87・MMX・SSE の状態を載せて読み出す命令の列と、両者の比べ方。

use super::*;

/// x87・SSE の差分試験で、状態の像を置く所 (EBX からの距離)。
pub(super) const IMAGE: i32 = -0x700;

/// x87・SSE の差分試験の汎用レジスタと状態のフラグ: EBX は scratch のページの中央 `ebx`、他は無作為。
/// SIMD の試験のレジスタ: EBX は scratch のページの中央 (オペランドは EBX ± 128)、EDI は MASKMOVQ・MASKMOVDQU の書く
/// scratch の後ろ寄り。返すのは (レジスタ, EFLAGS, scratch の番地)。
pub(super) fn simd_regs(rng: &mut Rng, native: &Native) -> ([u32; 8], u32, u32) {
    let scratch_at = native.scratch_addr();
    let (mut regs, flags) = state_regs(rng, scratch_at + (PAGE as u32) / 2);
    regs[7] = scratch_at + 3072 + rng.below(512);
    (regs, flags, scratch_at)
}

pub(super) fn state_regs(rng: &mut Rng, ebx: u32) -> ([u32; 8], u32) {
    let mut regs = [0u32; 8];
    for reg in &mut regs {
        *reg = rng.value();
    }
    regs[3] = ebx;
    (regs, rng.word() & Flags::STATUS)
}

/// 実 CPU で走らせる命令の列: EBX + IMAGE の像を読み込む命令 `load`、命令 `bytes`、像を EBX + IMAGE へ
/// 書き出す命令 `save` (どちらも ModRM の後に 32 ビットの距離を置く)。
pub(super) fn around_image(load: &[u8], bytes: &[u8], save: &[u8]) -> Vec<u8> {
    let mut program = load.to_vec();
    program.extend_from_slice(&IMAGE.to_le_bytes());
    program.extend_from_slice(bytes);
    program.extend_from_slice(save);
    program.extend_from_slice(&IMAGE.to_le_bytes());
    program
}

/// SSE・MMX の命令の r/m: 半分はメモリ `[ebx + disp8]` (半分は 16 の倍数)、半分はレジスタ (reg の欄も無作為)。
pub(super) fn simd_operand(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let reg = rng.below(8) as u8;
    if rng.chance() {
        bytes.push(0x43 | (reg << 3));
        let disp = if rng.chance() { (rng.below(16).cast_signed() - 8) * 16 } else { rng.below(240).cast_signed() - 120 };
        bytes.push(disp as u8);
    } else {
        bytes.push(0xC0 | (reg << 3) | rng.below(8) as u8);
    }
}

/// 試験を動かす CPU が Intel のものか (CPUID の葉 0 の作り手の名前が GenuineIntel)。
pub(super) fn intel() -> bool {
    // CPUID は x86-64 の全ての CPU にある (標準は __cpuid を安全な関数にした)。
    let leaf = std::arch::x86_64::__cpuid(0);
    [leaf.ebx, leaf.edx, leaf.ecx] == [u32::from_le_bytes(*b"Genu"), u32::from_le_bytes(*b"ineI"), u32::from_le_bytes(*b"ntel")]
}

/// SSE・MMX の差分試験の命令の後の汎用レジスタ (ESP を除く)・状態のフラグ・メモリ (状態の像 `image_at` からの像の欄を
/// 除く。実 CPU の側の `scratch`) を比べる。
pub(super) fn compare_rest(cpu: &Cpu, model: &Model, state: &State, scratch: &[u8], memory: &[u8], image_at: usize, what: &str) -> Result<(), String> {
    use sake_cpu::context::FX_BYTES;
    for (reg, expected) in Reg::ALL.into_iter().zip(state.regs) {
        if reg != Reg::Esp && cpu.reg(reg) != expected {
            return Err(format!("{reg:?} 参照 {:#x}、実 CPU {expected:#x} {what}", cpu.reg(reg)));
        }
    }
    if cpu.flags.bits() & Flags::STATUS != state.flags as u32 & Flags::STATUS {
        return Err(format!("フラグ 参照 {:#x}、実 CPU {:#x} {what}", cpu.flags.bits() & Flags::STATUS, state.flags as u32 & Flags::STATUS));
    }
    let mut expected_memory = scratch.to_vec();
    expected_memory[image_at..image_at + FX_BYTES].copy_from_slice(&memory[image_at..image_at + FX_BYTES]);
    if model.scratch != expected_memory {
        let at = model.scratch.iter().zip(&expected_memory).position(|(a, b)| a != b).unwrap_or(0);
        return Err(format!("メモリ +{at:#x} 参照 {:02x?}、実 CPU {:02x?} {what}", &model.scratch[at..(at + 16).min(PAGE)], &expected_memory[at..(at + 16).min(PAGE)]));
    }
    Ok(())
}

/// 種 0 から `cases` 未満の全てで `check` を走らせ、違いが無いことを確かめる (違いは先頭の 16 件を見せる)。
pub(super) fn all(check: fn(u64, &mut Native, bool) -> Result<(), String>, cases: u64, unmask: bool) {
    let mut native = Native::new();
    let mut failures = Vec::new();
    for seed in 0..cases {
        if let Err(failure) = check(seed, &mut native, unmask) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{} 件違う\n{}", failures.len(), failures.iter().take(16).cloned().collect::<Vec<_>>().join("\n"));
}

/// 実 CPU で、EBX + IMAGE の像を FXRSTOR で入れてから命令 `bytes` を一度実行し、FXSAVE で像を書き戻す (scratch のページは
/// `memory` から始める)。#MF・#XM (SIGFPE) なら命令を飛ばして FXSAVE (待たない命令) から続け、`true`。
///
/// # Safety
///
/// [`Native::run_catching`] と同じ: 命令は SSE か MMX の命令一つで、メモリのオペランドは EBX ± 128 か EDI (scratch のページの中)
/// だけ、揃っていない番地 (#GP) の命令でなく、分岐しない。
pub(super) unsafe fn run_between_fx(native: &mut Native, memory: &[u8], bytes: &[u8], regs: [u32; 8], flags: u32) -> (bool, State) {
    let program = around_image(&[0x0F, 0xAE, 0x8B], bytes, &[0x0F, 0xAE, 0x83]);
    native.scratch().copy_from_slice(memory);
    let mut state = State { regs, flags: u64::from(flags | 2) };
    // SAFETY: 呼び出し側の約束どおり。FXRSTOR は 7 バイトで、命令の後の FXSAVE から続ける。
    let trapped = unsafe { native.run_catching(&program, 7 + bytes.len(), &mut state) };
    (trapped, state)
}

/// 試験の仕組みが使うレジスタに触れない命令か: 命令の後の FXSAVE は EBX を使うので、EBX を書く命令 (`written`) は除き、
/// ESP は実 CPU の側では試験の仕組みのスタックを指すので、読み書きする命令 (`shown` に ESP が現れる) も除く。
pub(super) fn keeps_harness_registers(written: Option<Reg>, shown: &str) -> bool {
    !matches!(written, Some(Reg::Ebx | Reg::Esp)) && !shown.contains("Esp")
}
