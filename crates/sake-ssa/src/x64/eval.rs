//! 64 ビットの x86 のブロックの実行の、CPU ごとに違う所 ([`crate::eval::wide`])。

use sake_cpu::Flags;
use sake_isa::{Addr64, Bus};
use sake_x64::{Cpu, Reg, XmmReg, canonical};

use crate::eval::wide::{Done, Guest, Values};
use crate::eval::{BROKEN, Refused};
use crate::ir::vector::Datum;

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
    #[flux_rs::spec(fn(&Cpu, Input) -> Datum<u64>)]
    fn input(cpu: &Cpu, input: Input) -> Datum<u64> {
        Datum::Word(match input {
            Input::Reg(reg) => cpu.reg(reg),
            Input::Flags => u64::from(cpu.flags.bits()),
            Input::FsBase => cpu.fs_base,
            Input::GsBase => cpu.gs_base,
            Input::Mxcsr => u64::from(cpu.mxcsr.get()),
            Input::Xmm(xmm) => return Datum::Vector(cpu.xmm(xmm)),
        })
    }

    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<B, V>(&mut B, Effect, &V) -> Result<Done, Refused>)]
    fn perform<B: Bus<Addr64>, V: Values>(bus: &mut B, effect: Effect, values: &V) -> Result<Done, Refused> {
        let mut bytes = [0u8; 8];
        Ok(match effect {
            Effect::Load { width, addr } => {
                let out = bytes.get_mut(..usize::from(width.bytes())).ok_or(BROKEN)?;
                let Some(addr) = reach(values.word(addr)?, width.bytes()) else { return Ok(Done::Left) };
                match bus.load(addr, out) {
                    Ok(()) => Done::Word(u64::from_le_bytes(bytes)),
                    Err(_) => Done::Left,
                }
            }
            Effect::Store { width, addr, value: stored } => {
                bytes = values.word(stored)?.to_le_bytes();
                let data = bytes.get(..usize::from(width.bytes())).ok_or(BROKEN)?;
                let Some(addr) = reach(values.word(addr)?, width.bytes()) else { return Ok(Done::Left) };
                match bus.store(addr, data) {
                    Ok(()) => Done::Wrote(addr.get(), u64::from(width.bytes())),
                    Err(_) => Done::Left,
                }
            }
            Effect::LoadVector { addr } => {
                let mut bytes = [0u8; 16];
                let Some(addr) = reach(values.word(addr)?, 16) else { return Ok(Done::Left) };
                match bus.load(addr, &mut bytes) {
                    Ok(()) => Done::Vector(u128::from_le_bytes(bytes)),
                    Err(_) => Done::Left,
                }
            }
            Effect::StoreVector { addr, value } => {
                let bytes = values.vector(value)?.to_le_bytes();
                let Some(addr) = reach(values.word(addr)?, 16) else { return Ok(Done::Left) };
                match bus.store(addr, &bytes) {
                    Ok(()) => Done::Wrote(addr.get(), 16),
                    Err(_) => Done::Left,
                }
            }
            Effect::Leave { when } => {
                if values.word(when)? == 0 {
                    Done::Word(0)
                } else {
                    Done::Left
                }
            }
        })
    }

    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<V>(&Cpu, State, &V) -> Result<Cpu, Refused>)]
    fn after<V: Values>(entry: &Cpu, state: State, values: &V) -> Result<Cpu, Refused> {
        let mut cpu = *entry;
        for (reg, new) in Reg::ALL.into_iter().zip(state.regs) {
            cpu.set_reg(reg, values.word(new)?);
        }
        for (xmm, new) in XmmReg::ALL.into_iter().zip(state.xmm) {
            cpu.set_xmm(xmm, values.vector(new)?);
        }
        cpu.flags = Flags::from_bits(u32::try_from(values.word(state.flags)?).map_err(|_| BROKEN)?);
        cpu.rip = values.word(state.rip)?;
        Ok(cpu)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Cpu) -> u64)]
    fn flags(cpu: &Cpu) -> u64 {
        u64::from(cpu.flags.bits())
    }
}
