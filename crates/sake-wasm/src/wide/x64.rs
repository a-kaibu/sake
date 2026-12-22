//! x86-64 のブロックの状態の記憶の並びと、参照実行器 (sake-x64) の状態との行き来。

use core::iter::Zip;

use sake_cpu::Flags;
use sake_cpu::exec::BlockLimit;
use sake_isa::{Addr64, Bus, Gate};
use sake_ssa::ir::Value;
use sake_ssa::lift::Reach;
use sake_ssa::isa::{Isa, Register};
use sake_ssa::x64::lift::{lift, reach};
use sake_ssa::x64::{Block, Effect, Input, State, X64};
use sake_x64::exec::{Exit, completed, fetch_decode, step_inst};
use sake_x64::inst::Inst;
use sake_x64::{Cpu, Reg, Width};

use super::dispatch::Arch;
use super::abi::{put, word};
use super::{Act, Data, Size, Target, abi};
use crate::abi::Bases;

/// レジスタの後の、RFLAGS・FS と GS の基底の欄の番号。
const FLAGS: u32 = 16;
const FS_BASE: u32 = 17;
const GS_BASE: u32 = 18;

/// 状態の記憶のバイト数。
pub const STATE_LEN: usize = 216;
const _: () = assert!(abi::slot(X64::SLOTS) == 216, "STATE_LEN と同じにする");

impl Target for X64 {
    type Outs = Zip<core::iter::Map<<Reg as Register>::All, fn(Reg) -> Input>, core::array::IntoIter<Value, 16>>;
    const SLOTS: u32 = 19;

    ///
    /// 篩型で絞らない: 欄の番号の表の値
    #[flux_rs::spec(fn(Input) -> u32)]
    fn slot(input: Input) -> u32 {
        match input {
            Input::Reg(reg) => u32::from(reg.number()),
            Input::Flags => FLAGS,
            Input::FsBase => FS_BASE,
            Input::GsBase => GS_BASE,
        }
    }

    fn outs(state: State) -> Self::Outs {
        let named: fn(Reg) -> Input = Input::Reg;
        Reg::all().map(named).zip(state.regs)
    }

    fn act(effect: Effect) -> Act {
        match effect {
            Effect::Load { width, addr } => Act::Load { size: size(width), addr },
            Effect::Store { width, addr, value } => Act::Store { addr, data: Data::One(size(width), value), when: None },
            Effect::Leave { when } => Act::Leave { when },
        }
    }
}

impl Arch for X64 {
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
        Addr64::new(cpu.rip)
    }

    fn traps_after_each(cpu: &Cpu) -> bool {
        cpu.flags.any(Flags::TF)
    }

    fn decode<B: Bus<Addr64>>(bus: &mut B, at: Addr64) -> Result<Inst, Exit> {
        fetch_decode(bus, at.get())
    }

    fn reach(inst: Inst) -> Reach {
        reach(inst.op)
    }

    ///
    /// 篩型で絞らない: 完了の数は 0 か 1 で、統括は足すだけ
    #[flux_rs::spec(fn(&mut Cpu, &mut B, Inst) -> (u64, Option<Exit>))]
    fn step<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: Inst) -> (u64, Option<Exit>) {
        match step_inst(cpu, bus, inst) {
            Ok(_) => (1, None),
            Err(exit) => (completed(exit), Some(exit)),
        }
    }

    fn lift<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Block {
        lift(bus, start.get(), gate, limit)
    }

    ///
    /// 篩型で絞らない: 記憶の長さは定数 (docs/flux.md)
    #[flux_rs::spec(fn(&Cpu, Bases) -> [u8; _])]
    fn encode(cpu: &Cpu, bases: Bases) -> [u8; STATE_LEN] {
        let mut bytes = [0u8; STATE_LEN];
        abi::begin(&mut bytes, cpu.rip, bases);
        for reg in Reg::ALL {
            put(&mut bytes, abi::slot(X64::slot(Input::Reg(reg))), &cpu.reg(reg).to_le_bytes());
        }
        for (index, value) in [(FLAGS, u64::from(cpu.flags.bits())), (FS_BASE, cpu.fs_base), (GS_BASE, cpu.gs_base)] {
            put(&mut bytes, abi::slot(index), &value.to_le_bytes());
        }
        bytes
    }

    ///
    /// 篩型で絞らない: 命令の数はどの値でも
    #[flux_rs::spec(fn(&[u8; _], &mut Cpu) -> Option<u64>)]
    fn decode_state(bytes: &[u8; STATE_LEN], cpu: &mut Cpu) -> Option<u64> {
        let steps = word(bytes, abi::STEPS)?;
        let mut next = *cpu;
        next.rip = word(bytes, abi::NEXT)?;
        for reg in Reg::ALL {
            next.set_reg(reg, word(bytes, abi::slot(X64::slot(Input::Reg(reg))))?);
        }
        next.flags = Flags::from_bits(abi::flags::<<X64 as Isa>::LazyOp>(bytes, FLAGS)?);
        *cpu = next;
        Some(steps)
    }
}

/// 幅の大きさ。
///
/// # 契約
/// - 後: 幅のバイト数の [`Size`]
const fn size(width: Width) -> Size {
    match width {
        Width::W8 => Size::B1,
        Width::W16 => Size::B2,
        Width::W32 => Size::B4,
        Width::W64 => Size::B8,
    }
}
