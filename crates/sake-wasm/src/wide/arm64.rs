//! Arm64 のブロックの状態の記憶の並びと、参照実行器 (sake-arm64) の状態との行き来。

use core::iter::{FilterMap, Repeat, Zip, repeat};

use sake_arm64::{Cpu, untagged};
use sake_arm64::exec::{Exit, completed, fetch_decode, step_inst};
use sake_arm64::inst::{Inst, MemSize};
use sake_cpu::exec::BlockLimit;
use sake_isa::{Addr64, Bus, Gate};
use sake_ssa::arm64::lift::{lift, reach};
use sake_ssa::arm64::{self, Arm64, Block, Effect, INPUTS, Input, State, with_words};
use sake_ssa::ir::Value;
use sake_ssa::ir::vector::Packed;
use sake_ssa::isa::{Entry, Isa};
use sake_ssa::lift::Reach;

use super::abi::{put, word};
use super::dispatch::Arch;
use super::{Act, Data, Size, Target, abi};
use crate::abi::Bases;

/// 状態の記憶のバイト数。
pub const STATE_LEN: usize = 360;
const _: () = assert!(abi::slot(Arm64::SLOTS) == 360, "STATE_LEN と同じにする");

impl Target for Arm64 {
    type Outs = FilterMap<Zip<<Input as Entry>::All, Repeat<State>>, fn((Input, State)) -> Option<(Input, Value)>>;
    const WORDS: u32 = u32::from_le_bytes([INPUTS, 0, 0, 0]);
    const SLOTS: u32 = Self::WORDS;
    const TAGS: bool = true;

    ///
    /// 篩型で絞らない: 欄の番号の表の値
    #[flux_rs::spec(fn(Input) -> u32)]
    fn slot(input: Input) -> u32 {
        u32::from(input.number())
    }

    fn outs(state: State) -> Self::Outs {
        let named: fn((Input, State)) -> Option<(Input, Value)> = |(input, state)| if input == Input::Nzcv { None } else { state.of(input).map(|value| (input, value)) };
        Input::all().zip(repeat(state)).filter_map(named)
    }

    fn act(effect: Effect) -> Act {
        match effect {
            Effect::Load { size: bytes, addr } => Act::Load { size: size(bytes), addr },
            Effect::Store { addr, data, when } => {
                let data = match data {
                    arm64::Data::One(bytes, value) => Data::One(size(bytes), value),
                    arm64::Data::Two(values) => Data::Two(values),
                };
                Act::Store { addr, data, when }
            }
            Effect::Leave { when } => Act::Leave { when },
        }
    }

    fn packed(op: Packed) -> Packed {
        op
    }
}

/// 大きさ。
///
/// # 契約
/// - 後: 同じバイト数の [`Size`]
const fn size(size: MemSize) -> Size {
    match size {
        MemSize::B1 => Size::B1,
        MemSize::B2 => Size::B2,
        MemSize::B4 => Size::B4,
        MemSize::B8 => Size::B8,
    }
}

impl Arch for Arm64 {
    type Cpu = Cpu;
    type Inst = Inst;
    type Exit = Exit;
    type Bytes = [u8; STATE_LEN];
    const BLANK: [u8; STATE_LEN] = [0; STATE_LEN];
    const BUDGET: Exit = Exit::Budget;

    fn gate(at: Addr64) -> Exit {
        Exit::Gate(at)
    }

    fn pc(cpu: &Cpu) -> Addr64 {
        Addr64::new(cpu.pc)
    }

    /// 利用者のコードを一命令ごとに止める状態は無い。
    fn traps_after_each(_cpu: &Cpu) -> bool {
        false
    }

    fn decode<B: Bus<Addr64>>(bus: &mut B, at: Addr64) -> Result<Inst, Exit> {
        fetch_decode(bus, at.get())
    }

    fn reach(inst: Inst) -> Reach {
        reach(inst)
    }

    ///
    /// 篩型で絞らない: 完了の数は 0 か 1 で、統括は足すだけ
    #[flux_rs::spec(fn(&mut Cpu, &mut B, Inst) -> (u64, Option<Exit>))]
    fn step<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: Inst) -> (u64, Option<Exit>) {
        match step_inst(cpu, bus, inst) {
            Ok(()) => (1, None),
            Err(exit) => (completed(exit), Some(exit)),
        }
    }

    fn lift<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Block {
        lift(bus, start.get(), gate, limit)
    }

    /// 命令の数は 0、フラグは遅延していない形にする。
    ///
    /// 篩型で絞らない: 記憶の長さは定数 (docs/flux.md)
    #[flux_rs::spec(fn(&Cpu, Bases) -> [u8; _])]
    fn encode(cpu: &Cpu, bases: Bases) -> [u8; STATE_LEN] {
        let mut bytes = Arm64::BLANK;
        abi::begin(&mut bytes, cpu.pc, bases);
        for input in Input::all() {
            put(&mut bytes, abi::slot(Arm64::slot(input)), &input.read(cpu).to_le_bytes());
        }
        bytes
    }

    ///
    /// 篩型で絞らない: 命令の数はどの値でも
    #[flux_rs::spec(fn(&[u8; _], &mut Cpu) -> Option<u64>)]
    fn decode_state(bytes: &[u8; STATE_LEN], cpu: &mut Cpu) -> Option<u64> {
        let steps = word(bytes, abi::STEPS)?;
        let flags = abi::flags::<<Arm64 as Isa>::LazyOp>(bytes, Arm64::slot(Input::Nzcv))?;
        let mut next = with_words(cpu, |input| if input == Input::Nzcv { Some(u64::from(flags)) } else { word(bytes, abi::slot(Arm64::slot(input))) })?;
        // 生成したコードは飛ぶ先の札を除かない: 札のある先は、つないだブロックに無いので、必ずここへ戻る。
        next.pc = untagged(word(bytes, abi::NEXT)?);
        *cpu = next;
        Some(steps)
    }
}
