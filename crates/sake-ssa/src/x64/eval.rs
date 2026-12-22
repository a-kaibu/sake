//! 64 ビットの x86 のブロックの実行の、CPU ごとに違う所 ([`crate::eval::wide`])。

use sake_cpu::Flags;
use sake_isa::{Addr64, Bus};
use sake_x64::{Cpu, Reg, canonical};

use crate::eval::wide::{Done, Guest};
use crate::eval::{BROKEN, Refused};
use crate::ir::Value;

use super::{Effect, Input, State, X64};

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

impl Guest for X64 {
    type Cpu = Cpu;

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Cpu, u64) -> Result<(), Refused>)]
    fn admit(cpu: &Cpu, start: u64) -> Result<(), Refused> {
        if cpu.rip != start {
            return Err(Refused::Elsewhere);
        }
        if cpu.flags.any(Flags::TF) { Err(Refused::SingleStep) } else { Ok(()) }
    }

    ///
    /// 篩型で絞らない: 状態の値はどの値でも
    #[flux_rs::spec(fn(&Cpu, Input) -> u64)]
    fn input(cpu: &Cpu, input: Input) -> u64 {
        match input {
            Input::Reg(reg) => cpu.reg(reg),
            Input::Flags => u64::from(cpu.flags.bits()),
            Input::FsBase => cpu.fs_base,
            Input::GsBase => cpu.gs_base,
        }
    }

    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<B, F>(&mut B, Effect, F) -> Result<Done, Refused>)]
    fn perform<B: Bus<Addr64>, F: Fn(Value) -> Result<u64, Refused>>(bus: &mut B, effect: Effect, value: F) -> Result<Done, Refused> {
        let mut bytes = [0u8; 8];
        Ok(match effect {
            Effect::Load { width, addr } => {
                let out = bytes.get_mut(..usize::from(width.bytes())).ok_or(BROKEN)?;
                let Some(addr) = reach(value(addr)?, width.bytes()) else { return Ok(Done::Left) };
                match bus.load(addr, out) {
                    Ok(()) => Done::Value(u64::from_le_bytes(bytes)),
                    Err(_) => Done::Left,
                }
            }
            Effect::Store { width, addr, value: stored } => {
                bytes = value(stored)?.to_le_bytes();
                let data = bytes.get(..usize::from(width.bytes())).ok_or(BROKEN)?;
                let Some(addr) = reach(value(addr)?, width.bytes()) else { return Ok(Done::Left) };
                match bus.store(addr, data) {
                    Ok(()) => Done::Wrote(addr.get(), u64::from(width.bytes())),
                    Err(_) => Done::Left,
                }
            }
            Effect::Leave { when } => {
                if value(when)? == 0 {
                    Done::Value(0)
                } else {
                    Done::Left
                }
            }
        })
    }

    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<F>(&Cpu, State, F) -> Result<Cpu, Refused>)]
    fn after<F: Fn(Value) -> Result<u64, Refused>>(entry: &Cpu, state: State, value: F) -> Result<Cpu, Refused> {
        let mut cpu = *entry;
        for (reg, new) in Reg::ALL.into_iter().zip(state.regs) {
            cpu.set_reg(reg, value(new)?);
        }
        cpu.flags = Flags::from_bits(u32::try_from(value(state.flags)?).map_err(|_| BROKEN)?);
        cpu.rip = value(state.rip)?;
        Ok(cpu)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Cpu) -> u64)]
    fn flags(cpu: &Cpu) -> u64 {
        u64::from(cpu.flags.bits())
    }
}
