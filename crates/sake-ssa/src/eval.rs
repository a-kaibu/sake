//! ブロックの実行: 参照実行器 (sake-cpu の `exec::step`) を命令の数だけ動かしたのと同じ止まり方。
//!
//! 作用を順に行い、値はそれが決まる時 ([`Block::times`]) に計算する。作用が失敗したら、その命令の
//! 前の状態 (直前の statepoint) で止まる。命令の書き込みは命令の最後にあるので、失敗した命令は
//! メモリを変えない。

use alloc::vec::Vec;

use sake_cpu::exec::{Bus, MemFault};
use sake_cpu::{Cpu, Flags, Reg, Width};

use crate::ir::{Block, Effect, Input, Node, State, Value};

/// 実行の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 完了した命令の数。
    pub steps: usize,
    /// 止まったときの状態。
    pub cpu: Cpu,
    /// 作用が失敗したなら、その失敗。
    pub fault: Option<MemFault>,
}

/// 実行しなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 値の番号の約束 ([`Block::well_formed`]) が成り立たない。
    Malformed,
    /// EIP がブロックの最初のアドレスでない。
    Elsewhere,
    /// TF が立っている (一命令ごとに止まる。ブロックは TF = 0 のときだけ使う)。
    SingleStep,
}

struct Machine<'a> {
    block: &'a Block,
    entry: Cpu,
    values: Vec<u32>,
    loaded: Vec<u32>,
    order: Vec<usize>,
    times: Vec<u32>,
    cursor: usize,
}

impl Machine<'_> {
    fn value(&self, value: Value) -> Result<u32, Refused> {
        self.values.get(value.index()).copied().ok_or(Refused::Malformed)
    }

    /// 時 `time` までに決まる値を計算する。
    fn compute(&mut self, time: u32) -> Result<(), Refused> {
        while let Some(&at) = self.order.get(self.cursor) {
            if self.times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            let node = self.block.nodes.get(at).copied().ok_or(Refused::Malformed)?;
            let value = match node {
                Node::Const(value) => value,
                Node::Input(input) => match input {
                    Input::Reg(reg) => self.entry.reg(reg),
                    Input::Flags => self.entry.flags.bits(),
                    Input::FsBase => self.entry.fs_base,
                    Input::GsBase => self.entry.gs_base,
                },
                Node::Load(effect) => {
                    let k = usize::try_from(effect).map_err(|_| Refused::Malformed)?;
                    self.loaded.get(k).copied().ok_or(Refused::Malformed)?
                }
                Node::Bin(op, a, b) => op.apply(self.value(a)?, self.value(b)?),
                Node::Select(c, a, b) => {
                    if self.value(c)? != 0 {
                        self.value(a)?
                    } else {
                        self.value(b)?
                    }
                }
            };
            *self.values.get_mut(at).ok_or(Refused::Malformed)? = value;
            self.cursor = self.cursor.saturating_add(1);
        }
        Ok(())
    }

    fn state(&self, state: State) -> Result<Cpu, Refused> {
        let mut cpu = self.entry;
        for (reg, value) in Reg::ALL.into_iter().zip(state.regs) {
            cpu.set_reg(reg, self.value(value)?);
        }
        cpu.flags = Flags::from_bits(self.value(state.flags)?);
        cpu.eip = self.value(state.eip)?;
        Ok(cpu)
    }
}

fn bytes(width: Width) -> usize {
    match width {
        Width::W8 => 1,
        Width::W16 => 2,
        Width::W32 => 4,
    }
}

/// 作用を行う。読み出しなら読んだ値。
fn perform<B: Bus>(machine: &Machine<'_>, bus: &mut B, effect: Effect) -> Result<Result<u32, MemFault>, Refused> {
    let mut four = [0u8; 4];
    let len = bytes(effect.width());
    Ok(match effect {
        Effect::Load { width: _, addr } => {
            let out = four.get_mut(..len).ok_or(Refused::Malformed)?;
            bus.load(machine.value(addr)?, out).map(|()| u32::from_le_bytes(four))
        }
        Effect::Store { width: _, addr, value } => {
            four = machine.value(value)?.to_le_bytes();
            let data = four.get(..len).ok_or(Refused::Malformed)?;
            bus.store(machine.value(addr)?, data).map(|()| 0)
        }
    })
}

/// `cpu` からブロックを実行する。メモリは `bus` を通して読み書きする。
///
/// # Errors
///
/// 約束の成り立たないブロック、EIP が違う、TF が立っているなら [`Refused`] (何も変えない)。
pub fn eval<B: Bus>(block: &Block, cpu: &Cpu, bus: &mut B) -> Result<Ran, Refused> {
    if !block.well_formed() {
        return Err(Refused::Malformed);
    }
    if cpu.eip != block.start {
        return Err(Refused::Elsewhere);
    }
    if cpu.flags.any(Flags::TF) {
        return Err(Refused::SingleStep);
    }
    let times = block.times().ok_or(Refused::Malformed)?;
    let mut order: Vec<usize> = (0..block.nodes.len()).collect();
    order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
    let mut machine = Machine {
        block,
        entry: *cpu,
        values: alloc::vec![0; block.nodes.len()],
        loaded: alloc::vec![0; block.effects.len()],
        order,
        times,
        cursor: 0,
    };
    let mut now = *cpu;
    for (done, step) in block.steps.iter().enumerate() {
        for k in step.first..step.end {
            machine.compute(k)?;
            let at = usize::try_from(k).map_err(|_| Refused::Malformed)?;
            let effect = block.effects.get(at).copied().ok_or(Refused::Malformed)?;
            match perform(&machine, bus, effect)? {
                Ok(value) => *machine.loaded.get_mut(at).ok_or(Refused::Malformed)? = value,
                Err(fault) => return Ok(Ran { steps: done, cpu: now, fault: Some(fault) }),
            }
        }
        machine.compute(step.end)?;
        now = machine.state(step.after)?;
    }
    Ok(Ran { steps: block.steps.len(), cpu: now, fault: None })
}
