//! 入力の番号と CPU の状態の間の読み書き。

use sake_cpu::fpu::Fpu;
use sake_cpu::sse::Sse;
use sake_cpu::{Cpu, Flags, Reg};
use crate::ir::{Input, State};
use crate::isa::X86;
use super::{Machine, Refused};

/// 32 ビットの x86 の入口の状態 `cpu` の値。
pub(super) fn entry(cpu: &Cpu, input: Input) -> u32 {
    match input {
        Input::Reg(reg) => cpu.reg(reg),
        Input::Flags => cpu.flags.bits(),
        Input::FsBase => cpu.fs_base,
        Input::GsBase => cpu.gs_base,
    }
}

/// 入口の状態のレジスタ・EFLAGS・EIP を `state` の値に、SSE の状態を `sse`、x87 の状態を `fpu` にした状態。
pub(super) fn cpu_after(machine: &Machine<'_, X86>, entry: &Cpu, state: State, sse: Sse, fpu: Fpu) -> Result<Cpu, Refused> {
    let mut cpu = *entry;
    cpu.sse = sse;
    cpu.fpu = fpu;
    for (reg, value) in Reg::ALL.into_iter().zip(state.regs) {
        cpu.set_reg(reg, machine.value(value)?);
    }
    cpu.flags = Flags::from_bits(machine.value(state.flags)?);
    cpu.eip = machine.value(state.eip)?;
    Ok(cpu)
}
