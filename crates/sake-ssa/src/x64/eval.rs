//! 64 ビットの x86 のブロックの実行: 参照実行器 (sake-x64 の `exec::step`) を、完了する命令の数だけ動かしたのと同じ状態で止まる。

use sake_cpu::Flags;
use sake_isa::{Addr64, Bus};
use sake_x64::{Cpu, Reg, Width, canonical};

use crate::eval::{BROKEN, Machine, Refused};

use super::{Block, Effect, Input, State, X64};

/// 実行の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 完了した命令の数。
    pub steps: usize,
    /// 止まったときの状態。
    pub cpu: Cpu,
    /// 次の命令が完了しなかったので、その前で止まった。理由は、参照実行器でその命令を実行すると分かる。
    pub left: bool,
    /// 最後に完了した命令がブロックの命令のバイトを書き換えたので、そこで止まった。
    pub rewritten: bool,
}

/// 番地 `addr` から `len` バイトの両端が正準なら、その番地。
///
/// # 契約
/// - 拒む: 最初か最後のバイトの番地が正準でなければ `None`
/// - 後: `addr` の番地
///
/// 篩型で絞らない: 番地はどの値でも (正準でなければ拒む)
#[flux_rs::spec(fn(u64, u8) -> Option<Addr64>)]
fn reach(addr: u64, len: u8) -> Option<Addr64> {
    let last = addr.wrapping_add(u64::from(len).wrapping_sub(1));
    (canonical(addr) && canonical(last)).then_some(Addr64::new(addr))
}

/// 作用を行う。読み出しなら読んだ値、できなければ `None`。
///
/// # 契約
/// - 拒む: 値の番号がブロックの外なら `Broken`
/// - 後: 読み出しなら 0 で広げた値、他の成功は 0、命令が完了しないなら `None`
/// - 変える: bus
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値は全てのビットの並び
#[flux_rs::spec(fn<B>(&Machine<X64>, &mut B, Effect) -> Result<Option<u64>, Refused>)]
fn perform<B: Bus<Addr64>>(machine: &Machine<'_, X64>, bus: &mut B, effect: Effect) -> Result<Option<u64>, Refused> {
    let mut bytes = [0u8; 8];
    match effect {
        Effect::Load { width, addr } => {
            let out = bytes.get_mut(..usize::from(width.bytes())).ok_or(BROKEN)?;
            let Some(addr) = reach(machine.value(addr)?, width.bytes()) else { return Ok(None) };
            match bus.load(addr, out) {
                Ok(()) => Ok(Some(u64::from_le_bytes(bytes))),
                Err(_) => Ok(None),
            }
        }
        Effect::Store { width, addr, value } => {
            bytes = machine.value(value)?.to_le_bytes();
            let data = bytes.get(..usize::from(width.bytes())).ok_or(BROKEN)?;
            let Some(addr) = reach(machine.value(addr)?, width.bytes()) else { return Ok(None) };
            match bus.store(addr, data) {
                Ok(()) => Ok(Some(0)),
                Err(_) => Ok(None),
            }
        }
        Effect::Leave { when } => Ok((machine.value(when)? == 0).then_some(0)),
    }
}

/// 命令の後の状態。
///
/// # 契約
/// - 拒む: 値の番号がブロックの外なら `Broken`
/// - 後: 入口の状態 `entry` のレジスタ・RFLAGS・RIP を `state` の値にした状態
fn cpu_after(machine: &Machine<'_, X64>, entry: &Cpu, state: State) -> Result<Cpu, Refused> {
    let mut cpu = *entry;
    for (reg, value) in Reg::ALL.into_iter().zip(state.regs) {
        cpu.set_reg(reg, machine.value(value)?);
    }
    cpu.flags = Flags::from_bits(u32::try_from(machine.value(state.flags)?).map_err(|_| BROKEN)?);
    cpu.rip = machine.value(state.rip)?;
    Ok(cpu)
}

/// `addr` から幅 `width` の書き込みがブロックの命令の範囲に重なるか。
///
/// # 契約
/// - 後: 書き込みの番地のどれかがブロックの命令の範囲の中か
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn(&Block, u64, Width) -> bool)]
fn overlaps(block: &Block, addr: u64, width: Width) -> bool {
    let len = block.end.wrapping_sub(block.start);
    (0..u64::from(width.bytes())).any(|at| addr.wrapping_add(at).wrapping_sub(block.start) < len)
}

/// `cpu` からブロックを実行する。メモリは `bus` を通して読み書きし、書き込みのたびに `rewritten(bus)` を問う。
///
/// # Errors
///
/// 約束の成り立たないブロック、RIP が違う、TF が立っているなら [`Refused`] (何も変えない)。
///
/// # 契約
/// - 拒む: 約束の成り立たないブロックは `Malformed`、RIP がブロックの先頭でなければ `Elsewhere`、TF が立っていれば `SingleStep`。確かめた約束の後で番号が外れれば `Broken`、命令の遅延したフラグが statepoint の RFLAGS と違えば `Lazy`
/// - 後: 参照実行器を、完了する命令の数だけ動かしたのと同じ状態。完了しない命令の前で止まれば left、ブロックの命令の範囲への書き込みか `rewritten` が真ならその命令の後で止まり rewritten を立てる @test(x64_blocks_and_their_rewrites_match_the_reference)
/// - 変える: bus
/// - 失敗: 変えうる bus — Malformed・Elsewhere・SingleStep は何も変えない。Lazy と Broken は、その命令までの書き込みを済ませている @test(x64_blocks_and_their_rewrites_match_the_reference)
pub fn eval_watched<B: Bus<Addr64>>(block: &Block, cpu: &Cpu, bus: &mut B, rewritten: impl Fn(&B) -> bool) -> Result<Ran, Refused> {
    let mut machine = Machine::new(block)?;
    if cpu.rip != block.start {
        return Err(Refused::Elsewhere);
    }
    if cpu.flags.any(Flags::TF) {
        return Err(Refused::SingleStep);
    }
    let input = |input: Input| match input {
        Input::Reg(reg) => cpu.reg(reg),
        Input::Flags => u64::from(cpu.flags.bits()),
        Input::FsBase => cpu.fs_base,
        Input::GsBase => cpu.gs_base,
    };
    let mut now = *cpu;
    for (done, step) in block.steps.iter().enumerate() {
        let mut changed = false;
        for k in step.range() {
            machine.compute(k, input)?;
            let at = usize::try_from(k).map_err(|_| BROKEN)?;
            let effect = block.effect(at).ok_or(BROKEN)?;
            let Some(value) = perform(&machine, bus, effect)? else {
                return Ok(Ran { steps: done, cpu: now, left: true, rewritten: false });
            };
            machine.loaded(k, value)?;
            if let Effect::Store { width, addr, value: _ } = effect {
                changed = overlaps(block, machine.value(addr)?, width) || rewritten(bus);
            }
        }
        machine.compute(step.range().end, input)?;
        now = cpu_after(&machine, cpu, step.after())?;
        if let Some(lazy) = step.lazy() {
            let prior = u32::try_from(machine.value(lazy.prior)?).map_err(|_| BROKEN)?;
            if lazy.op.apply(machine.value(lazy.a)?, machine.value(lazy.b)?, prior) != now.flags.bits() {
                return Err(Refused::Lazy);
            }
        }
        if changed {
            return Ok(Ran { steps: done.saturating_add(1), cpu: now, left: false, rewritten: true });
        }
    }
    Ok(Ran { steps: block.steps.len(), cpu: now, left: false, rewritten: false })
}
