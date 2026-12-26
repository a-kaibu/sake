//! Arm64 のブロックの状態の記憶の並びと、参照実行器 (sake-arm64) の状態との行き来。

use core::array::IntoIter;
use core::iter::{Chain, FilterMap, Map, Zip};
use core::ops::Range;

use sake_arm64::{Cpu, Index, Vreg, untagged};
use sake_arm64::fp::Status;
use sake_arm64::exec::{Exit, completed, fetch_decode, step_inst};
use sake_arm64::inst::{Inst, MemSize};
use sake_cpu::exec::BlockLimit;
use sake_isa::{Addr64, Bus, Gate};
use sake_ssa::Rounding;
use sake_ssa::arm64::lift::{lift, outline, reach};
use sake_ssa::arm64::{self, Arm64, Block, Effect, Input, State, VECTORS, with_values};
use sake_ssa::ir::{Node, Value};
use sake_ssa::ir::vector::{Datum, Packed};
use sake_ssa::isa::{Entry, Isa};
use sake_ssa::lift::{Outline, Reach};

use super::abi::{put, vector, word};
use super::dispatch::Arch;
use super::{Act, Data, Size, Target, abi};
use crate::abi::Bases;

/// V レジスタの最初の欄の番号 (一つに二つずつ)。一語の状態の後の、16 バイトの境に並ぶ番号。
const V: u32 = u32::from_le_bytes([VECTORS, 0, 0, 0]).next_multiple_of(2);

/// 状態の記憶のバイト数。
pub const STATE_LEN: usize = 912;
const _: () = assert!(abi::slot(Arm64::SLOTS) == 912 && abi::slot(V).is_multiple_of(16), "STATE_LEN と同じにし、V は 16 バイトの境に並べる");

impl Target for Arm64 {
    type Outs = Chain<Chain<Zip<FilterMap<Range<u8>, fn(u8) -> Option<Input>>, IntoIter<Value, 31>>, IntoIter<(Input, Value), 5>>, Zip<Map<Range<u8>, fn(u8) -> Input>, IntoIter<Value, 32>>>;
    const WORDS: u32 = V;
    const SLOTS: u32 = V + 2 * 32;
    const TAGS: bool = true;

    ///
    /// 篩型で絞らない: 欄の番号の表の値
    fn slot(input: Input) -> u32 {
        match input {
            Input::V(reg) => V.saturating_add(u32::from(reg.number()).saturating_mul(2)),
            Input::X(_)
            | Input::Sp
            | Input::Nzcv
            | Input::Tpidr
            | Input::TpidrRo
            | Input::HeldAddr
            | Input::HeldBytes
            | Input::FloatStatus
            | Input::FloatControl => u32::from(input.number()),
        }
    }

    fn outs(state: State) -> Self::Outs {
        // 全状態を各欄へ写してから一つの値を探さず、レジスタの列を直接対応させる。
        let x: fn(u8) -> Option<Input> = |number| Index::new(number).map(Input::X);
        let v: fn(u8) -> Input = |number| Input::V(Vreg::new(number));
        let [addr, bytes] = state.held;
        let extra = [(Input::Sp, state.sp), (Input::Tpidr, state.tpidr), (Input::HeldAddr, addr), (Input::HeldBytes, bytes), (Input::FloatStatus, state.status)];
        (0..31).filter_map(x).zip(state.x).chain(extra).chain((0..32).map(v).zip(state.v.map(|value| value.0)))
    }

    fn act(effect: Effect) -> Act {
        match effect {
            Effect::Load { size: bytes, addr } => Act::Load { size: size(bytes), addr },
            Effect::LoadVector { addr } => Act::LoadVector { addr },
            Effect::Store { addr, data, when } => {
                let data = match data {
                    arm64::Data::One(bytes, value) => Data::One(size(bytes), value),
                    arm64::Data::Two(values) => Data::Two(values),
                    arm64::Data::Vector(value) => Data::Vector(value),
                    arm64::Data::Pair(values) => Data::Pair(values),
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

    fn rounding(cpu: &Cpu) -> Rounding {
        if cpu.status.register() & Status::INEXACT.register() == 0 { Rounding::Exact } else { Rounding::Rounded }
    }

    /// 丸める計算は、必ず FPCR を確かめる。
    fn rounds(block: &Block) -> bool {
        block.nodes.iter().any(|node| matches!(node, Node::Input(Input::FloatControl)))
    }

    fn lift<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit, rounding: Rounding) -> Block {
        lift(bus, start.get(), gate, limit, rounding)
    }

    fn outline<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Outline<Addr64> {
        outline(bus, start, gate, limit)
    }

    /// 命令の数は 0、フラグは遅延していない形にする。
    ///
    /// 篩型で絞らない: 記憶の長さは定数 (docs/flux.md)
    #[flux_rs::spec(fn(&Cpu, Bases) -> [u8; _])]
    fn encode(cpu: &Cpu, bases: Bases) -> [u8; STATE_LEN] {
        let mut bytes = Arm64::BLANK;
        abi::begin(&mut bytes, cpu.pc, bases);
        for input in Input::all() {
            let at = abi::slot(Arm64::slot(input));
            match input.read(cpu) {
                Datum::Word(word) => put(&mut bytes, at, &word.to_le_bytes()),
                Datum::Vector(vector) => put(&mut bytes, at, &vector.to_le_bytes()),
            }
        }
        bytes
    }

    ///
    /// 篩型で絞らない: 命令の数はどの値でも
    #[flux_rs::spec(fn(&[u8; _], &mut Cpu) -> Option<u64>)]
    fn decode_state(bytes: &[u8; STATE_LEN], cpu: &mut Cpu) -> Option<u64> {
        let steps = word(bytes, abi::STEPS)?;
        let flags = abi::flags::<<Arm64 as Isa>::LazyOp>(bytes, Arm64::slot(Input::Nzcv))?;
        let mut next = with_values(cpu, |input| {
            let at = abi::slot(Arm64::slot(input));
            match input {
                Input::Nzcv => Some(Datum::Word(u64::from(flags))),
                Input::V(_) => vector(bytes, at).map(Datum::Vector),
                Input::X(_)
                | Input::Sp
                | Input::Tpidr
                | Input::TpidrRo
                | Input::HeldAddr
                | Input::HeldBytes
                | Input::FloatStatus
                | Input::FloatControl => word(bytes, at).map(Datum::Word),
            }
        })?;
        // 生成したコードは飛ぶ先の札を除かない: 札のある先は、つないだブロックに無いので、必ずここへ戻る。
        next.pc = untagged(word(bytes, abi::NEXT)?);
        *cpu = next;
        Some(steps)
    }
}

#[cfg(test)]
mod outs_tests {
    use super::*;
    use sake_ssa::ir::V128;

    /// 全ての欄が違う値を持つ状態でも、入口番号順の元の走査と同じ列。
    #[test]
    fn arm64_outs_match_numbered_state_fields() {
        for seed in [0, 1, 127, 128, 65535, u32::MAX - 40, u32::MAX] {
            let value = |at: u32| Value(seed.wrapping_add(at));
            let state = State {
                x: core::array::from_fn(|at| value(u32::try_from(at).unwrap())),
                sp: value(31), nzcv: value(32), tpidr: value(33), held: [value(35), value(36)],
                status: value(37), pc: value(38), v: core::array::from_fn(|at| V128(value(39 + u32::try_from(at).unwrap()))),
            };
            let expected: Vec<_> = Input::all().filter_map(|input| if input == Input::Nzcv { None } else { state.of(input).map(|value| (input, value)) }).collect();
            assert_eq!(Arm64::outs(state).collect::<Vec<_>>(), expected);
            assert_eq!(expected.len(), 68);
        }
    }
}
