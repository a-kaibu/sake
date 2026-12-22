//! MMX の作用の実行: 参照実行器 (sake-cpu の `exec::step_inst`) で一つの命令を、ブロックのメモリの上でそのまま行う。番地と読む
//! 汎用レジスタの値は、作用の値を渡す。

use sake_cpu::exec::{Bus, Exit, step_inst};
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::{Atomicity, Inst, Op};
use sake_cpu::{Cpu, Flags};

use super::Fault;
use crate::ir::MmxStep;

/// 状態 `cpu` (x87 は `fpu`) で、番地 `addr`・読む汎用レジスタの値 `value` の MMX の命令 `step` を `bus` の上で行う。
///
/// # 契約
/// - 拒む: 参照実行器が MMX の命令で起こさない止まり方 (境界・実行量・扱わない命令) か、解読できない命令の長さなら `Err(())` (内部の不変条件の違反)
/// - 後: 命令の後の x87 の状態と、書いた汎用レジスタの値 (書かない命令は 0)。命令が止まったなら、その理由と、止まった後の x87 の状態 (メモリへ書けなければ TOP が 0) @test(mmx_blocks_match_the_reference)
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の失敗の理由だけ (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 状態の語と番地はどの値でも (参照の実行器が命令を実行するだけ)
#[flux_rs::spec(fn<B>(&mut B, MmxStep, &Cpu, Fpu, u32, u32) -> Result<Result<(Fpu, u32), (Fault, Fpu)>, ()>)]
pub(super) fn run<B: Bus>(bus: &mut B, step: MmxStep, cpu: &Cpu, fpu: Fpu, addr: u32, value: u32) -> Result<Result<(Fpu, u32), (Fault, Fpu)>, ()> {
    let mut cpu = Cpu { fpu, ..*cpu };
    cpu.eip = step.at;
    // TF は見ない (ブロックは TF = 0 のときだけ実行する)。
    cpu.flags = Flags::from_bits(cpu.flags.bits() & !Flags::TF);
    if let Some(reg) = step.op.source() {
        cpu.set_reg(reg, value);
    }
    let inst = Inst::new(step.len, Op::Mmx(step.op.get().at_address(addr)), Atomicity::Plain).ok_or(())?;
    match step_inst(&mut cpu, bus, inst) {
        Ok(_) => Ok(Ok((cpu.fpu, step.op.target().map_or(0, |at| cpu.reg(at.reg))))),
        Err(Exit::Fault(fault)) => Ok(Err((Fault::Memory(fault), cpu.fpu))),
        Err(Exit::Trap(trap)) => Ok(Err((Fault::Trap(trap), cpu.fpu))),
        Err(Exit::Budget | Exit::Gate(_) | Exit::Unsupported(_) | Exit::TimeStamp) => Err(()),
    }
}
