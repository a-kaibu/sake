//! Arm64 のブロックの実行の、CPU ごとに違う所 ([`crate::eval::wide`])。

use sake_arm64::{Cpu, untagged};
use sake_isa::{Addr64, Bus};

use crate::eval::wide::{Done, Guest, Values};
use crate::eval::{BROKEN, Refused};
use crate::ir::vector::Datum;
use crate::ir::{Kind, V128, Value};
use crate::isa::Entry;

use super::{Arm64, Data, Effect, Input, State, with_values};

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
        input.read(cpu)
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
            Effect::LoadVector { addr } => {
                let mut bytes = [0u8; 16];
                match bus.load(Addr64::new(untagged(values.word(addr)?)), &mut bytes) {
                    Ok(()) => Done::Vector(u128::from_le_bytes(bytes)),
                    Err(_) => Done::Left,
                }
            }
            Effect::Store { addr, data, when } => {
                if let Some(when) = when
                    && values.word(when)? == 0
                {
                    return Ok(Done::Word(0));
                }
                let mut bytes = [0u8; 32];
                let words = |low: Value, high: Value| Ok::<u128, Refused>(u128::from(values.word(low)?) | u128::from(values.word(high)?).wrapping_shl(64));
                let (low, high) = match data {
                    Data::One(_, one) => (u128::from(values.word(one)?), 0),
                    Data::Two([low, high]) => (words(low, high)?, 0),
                    Data::Vector(value) => (values.vector(value)?, 0),
                    Data::Pair([low, high]) => (values.vector(low)?, values.vector(high)?),
                };
                for (byte, new) in bytes.iter_mut().zip(low.to_le_bytes().into_iter().chain(high.to_le_bytes())) {
                    *byte = new;
                }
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
        let mut cpu = with_values(entry, |input| state.of(input).and_then(|new| match input.kind() {
            Kind::Word => values.word(new).ok().map(Datum::Word),
            Kind::Vector => values.vector(V128(new)).ok().map(Datum::Vector),
        })).ok_or(BROKEN)?;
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
