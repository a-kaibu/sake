//! CPU の状態と状態の記憶の間の写し。

use crate::abi::TrapCode;
use sake_isa::Operands;
use sake_num::Clamped;
use super::{BASELINE_STEPS, Bases, EIP, FLAGS, FS_BASE, GS_BASE, INTEGER_LEN, LAZY_A, LAZY_B, LAZY_OP, OPTIMIZED_STEPS, REGION_BASE, REGS, RUNNING, SIMD_LEN, TLB_BASE, TRAP_KIND, TRAP_VALUE, XMM_RANGE};

/// 状態の記憶の整数の部分の初めの内容 (`cpu` と速い経路の番地 `bases` を書き、命令の数とトラップを 0 にする)。
///
/// # 契約
/// - 後: 状態の記憶の初めの内容: `cpu` のレジスタ・EIP・EFLAGS (遅延していない: LAZY_OP は 0)・FS と GS の基底と、速い経路の番地 `bases` を書き、命令の数とトラップは 0 @test(every_run_matches_the_reference_from_cold_to_optimized)
#[must_use]
pub fn encode(cpu: &sake_cpu::Cpu, bases: Bases) -> [u8; INTEGER_LEN] {
    let mut bytes = [0u8; INTEGER_LEN];
    let mut put = |offset: u32, value: u32| {
        let start = usize::clamped(offset);
        if let Some(target) = bytes.get_mut(start..start.saturating_add(4)) {
            target.copy_from_slice(&value.to_le_bytes());
        }
    };
    for (index, reg) in (0u32..).zip(sake_cpu::Reg::ALL) {
        put(REGS.saturating_add(index.saturating_mul(4)), cpu.reg(reg));
    }
    put(EIP, cpu.eip);
    put(FLAGS, cpu.flags.bits());
    put(LAZY_OP, 0);
    put(FS_BASE, cpu.fs_base);
    put(GS_BASE, cpu.gs_base);
    put(TLB_BASE, bases.tlb);
    put(REGION_BASE, bases.region);
    bytes
}

/// 状態の記憶の SIMD の部分 ([`MXCSR`] から終わりまで) の初めの内容。
///
/// # 契約
/// - 後: 初めに `cpu` の MXCSR、12 バイト後から XMM0 から XMM7 (リトルエンディアン) を書き、残りは 0 @test(xmm_crosses_the_state_only_when_simd_is_synced)
#[must_use]
pub fn encode_simd(cpu: &sake_cpu::Cpu) -> [u8; SIMD_LEN] {
    let mut bytes = [0u8; SIMD_LEN];
    if let Some(target) = bytes.get_mut(..4) {
        target.copy_from_slice(&cpu.sse.mxcsr().to_le_bytes());
    }
    if let Some(xmm) = bytes.get_mut(XMM_RANGE) {
        for (slot, value) in xmm.as_chunks_mut::<16>().0.iter_mut().zip(cpu.sse.xmm) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// `bytes` の `at` からの 4 バイトの値 (リトルエンディアン)。
///
/// # 契約
/// - 拒む: `bytes` に収まらなければ `None`
/// - 後: `at` からの 4 バイトの値 @test(x87_state_round_trips_through_the_state_memory)
pub(super) fn word_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// `bytes` の `at` からの 8 バイトの値 (リトルエンディアン)。
///
/// # 契約
/// - 拒む: `bytes` に収まらなければ `None`
/// - 後: `at` からの 8 バイトの値 @test(x87_state_round_trips_through_the_state_memory)
pub(super) fn long_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// 状態の記憶の EFLAGS の欄 `flags` と遅延したフラグ (`op`・`a`・`b`) が表す EFLAGS。
///
/// # 契約
/// - 拒む: `op` が 0 でも演算の番号でもなければ `None`
/// - 後: `op` が 0 なら `flags`、でなければ LazyOp::from_code(op) の apply(a, b, flags) @test(lazy_flags_in_the_state_decode_to_the_reference_flags)
#[must_use]
fn flags(flags: u32, op: u32, a: u32, b: u32) -> Option<u32> {
    match op {
        0 => Some(flags),
        code => Some(sake_ssa::ir::LazyOp::from_code(code)?.apply(Operands { a, b }, flags)),
    }
}

/// `run` が返った後の状態の記憶の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Returned {
    /// 実行した命令の数。
    pub steps: u64,
    /// そのうち、最適化の段のブロックが実行した命令の数。
    pub optimized_steps: u64,
    /// トラップの種類と値 (理由が [`Code::Trap`] のときだけ意味がある)。
    pub trap: TrapCode,
    /// 最後に走ったブロックの先頭 ([`RUNNING`])。
    pub running: u32,
}

/// 状態の記憶から、レジスタ・EIP・フラグを `cpu` へ戻し、命令の数とトラップを返す。
///
/// # 契約
/// - 拒む: `bytes` が状態の記憶より短いか、二つの段の命令の数の和があふれるか、遅延したフラグの番号を知らなければ `None`
/// - 後: 状態の記憶のレジスタ・EIP・EFLAGS (遅延したフラグは作る) を `cpu` へ戻し、(命令の数 (二つの段の欄の和), 最適化の段の命令の数, トラップの種類と値, 最後に走ったブロックの先頭) を返す @test(every_run_matches_the_reference_from_cold_to_optimized)
/// - 失敗: 変えうる cpu — 読めた語までのレジスタと EIP。INTEGER_LEN バイトの記憶なら失敗しない @test(every_run_matches_the_reference_from_cold_to_optimized)
#[flux_rs::spec(fn(&[u8], &mut sake_cpu::Cpu) -> Option<Returned>)]
pub fn decode(bytes: &[u8], cpu: &mut sake_cpu::Cpu) -> Option<Returned> {
    let word = |offset: u32| word_at(bytes, usize::try_from(offset).ok()?);
    for (index, reg) in (0u32..).zip(sake_cpu::Reg::ALL) {
        cpu.set_reg(reg, word(REGS.saturating_add(index.saturating_mul(4)))?);
    }
    cpu.eip = word(EIP)?;
    cpu.flags = sake_cpu::Flags::from_bits(flags(word(FLAGS)?, word(LAZY_OP)?, word(LAZY_A)?, word(LAZY_B)?)?);
    let long = |offset: u32| long_at(bytes, usize::try_from(offset).ok()?);
    let (baseline_steps, optimized_steps) = (long(BASELINE_STEPS)?, long(OPTIMIZED_STEPS)?);
    let steps = baseline_steps.checked_add(optimized_steps)?;
    Some(Returned { steps, optimized_steps, trap: TrapCode { kind: word(TRAP_KIND)?.cast_signed(), value: word(TRAP_VALUE)?.cast_signed() }, running: word(RUNNING)? })
}

/// 状態の記憶の SIMD の部分 ([`MXCSR`] から) の XMM を `cpu` へ戻す (MXCSR はブロックが変えないので戻さない)。
///
/// # 契約
/// - 拒む: `bytes` が SIMD_LEN バイトより短ければ `None` (`cpu` は変えない)
/// - 後: 12 バイト後からの XMM0 から XMM7 を `cpu` へ戻す @test(xmm_crosses_the_state_only_when_simd_is_synced)
#[flux_rs::spec(fn(&[u8], &mut sake_cpu::Cpu) -> Option<()>)]
pub fn decode_simd(bytes: &[u8], cpu: &mut sake_cpu::Cpu) -> Option<()> {
    let xmm = bytes.get(XMM_RANGE)?;
    for (slot, value) in xmm.as_chunks::<16>().0.iter().zip(cpu.sse.xmm.iter_mut()) {
        *value = u128::from_le_bytes(*slot);
    }
    Some(())
}
