//! Arm64 のブロックの実行の、CPU ごとに違う所 ([`crate::eval::wide`])。

use sake_arm64::{Cpu, untagged};
use sake_isa::{Addr64, Bus};

use crate::eval::wide::{Done, Guest, Values};
use crate::eval::{BROKEN, Refused};
use crate::ir::vector::Datum;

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
    #[flux_rs::spec(fn(&Cpu, Input) -> Datum<u64>)]
    fn input(cpu: &Cpu, input: Input) -> Datum<u64> {
        Datum::Word(input.read(cpu))
    }

    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<B, V>(&mut B, Effect, &V) -> Result<Done, Refused>)]
    fn perform<B: Bus<Addr64>, V: Values>(bus: &mut B, effect: Effect, values: &V) -> Result<Done, Refused> {
        Ok(match effect {
            Effect::Load { size, addr } => {
                let mut bytes = [0u8; 8];
                let len = usize::try_from(size.span().bytes()).map_err(|_| BROKEN)?;
                match bus.load(Addr64::new(untagged(values.word(addr)?)), bytes.get_mut(..len).ok_or(BROKEN)?) {
                    Ok(()) => Done::Word(u64::from_le_bytes(bytes)),
                    Err(_) => Done::Left,
                }
            }
            Effect::Store { addr, data, when } => {
                if let Some(when) = when
                    && values.word(when)? == 0
                {
                    return Ok(Done::Word(0));
                }
                let (low, high) = match data {
                    Data::One(_, one) => (values.word(one)?, 0),
                    Data::Two([low, high]) => (values.word(low)?, values.word(high)?),
                };
                let bytes = (u128::from(high).wrapping_shl(64) | u128::from(low)).to_le_bytes();
                let len = usize::try_from(data.bytes()).map_err(|_| BROKEN)?;
                let addr = untagged(values.word(addr)?);
                match bus.store(Addr64::new(addr), bytes.get(..len).ok_or(BROKEN)?) {
                    Ok(()) => Done::Wrote(addr, data.bytes()),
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
        let mut cpu = with_words(entry, |input| state.of(input).and_then(|new| values.word(new).ok())).ok_or(BROKEN)?;
        cpu.pc = untagged(values.word(state.pc)?);
        Ok(cpu)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Cpu) -> u64)]
    fn flags(cpu: &Cpu) -> u64 {
        cpu.nzcv.register()
    }
}
