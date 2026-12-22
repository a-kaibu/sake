//! Arm64 のブロックの実行の、CPU ごとに違う所 ([`crate::eval::wide`])。

use sake_arm64::{Cpu, untagged};
use sake_isa::{Addr64, Bus};

use crate::eval::wide::{Done, Guest};
use crate::eval::{BROKEN, Refused};
use crate::ir::Value;

use super::{Arm64, Data, Effect, Input, State, with_words};

impl Guest for Arm64 {
    type Cpu = Cpu;

    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Cpu, u64) -> Result<(), Refused>)]
    fn admit(cpu: &Cpu, start: u64) -> Result<(), Refused> {
        if cpu.pc == start { Ok(()) } else { Err(Refused::Elsewhere) }
    }

    ///
    /// 篩型で絞らない: 状態の値はどの値でも
    #[flux_rs::spec(fn(&Cpu, Input) -> u64)]
    fn input(cpu: &Cpu, input: Input) -> u64 {
        input.read(cpu)
    }

    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<B, F>(&mut B, Effect, F) -> Result<Done, Refused>)]
    fn perform<B: Bus<Addr64>, F: Fn(Value) -> Result<u64, Refused>>(bus: &mut B, effect: Effect, value: F) -> Result<Done, Refused> {
        Ok(match effect {
            Effect::Load { size, addr } => {
                let mut bytes = [0u8; 8];
                let len = usize::try_from(size.span().bytes()).map_err(|_| BROKEN)?;
                match bus.load(Addr64::new(untagged(value(addr)?)), bytes.get_mut(..len).ok_or(BROKEN)?) {
                    Ok(()) => Done::Value(u64::from_le_bytes(bytes)),
                    Err(_) => Done::Left,
                }
            }
            Effect::Store { addr, data, when } => {
                if let Some(when) = when
                    && value(when)? == 0
                {
                    return Ok(Done::Value(0));
                }
                let (low, high) = match data {
                    Data::One(_, one) => (value(one)?, 0),
                    Data::Two([low, high]) => (value(low)?, value(high)?),
                };
                let bytes = (u128::from(high).wrapping_shl(64) | u128::from(low)).to_le_bytes();
                let len = usize::try_from(data.bytes()).map_err(|_| BROKEN)?;
                let addr = untagged(value(addr)?);
                match bus.store(Addr64::new(addr), bytes.get(..len).ok_or(BROKEN)?) {
                    Ok(()) => Done::Wrote(addr, data.bytes()),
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
        let mut cpu = with_words(entry, |input| state.of(input).and_then(|new| value(new).ok())).ok_or(BROKEN)?;
        cpu.pc = untagged(value(state.pc)?);
        Ok(cpu)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Cpu) -> u64)]
    fn flags(cpu: &Cpu) -> u64 {
        cpu.nzcv.register()
    }
}
