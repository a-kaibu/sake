//! x86-64 のブロックの状態の記憶の並びと、参照実行器 (sake-x64) の状態との行き来。

use core::array::IntoIter;
use core::iter::{Chain, Map, Zip};

use sake_cpu::Flags;
use sake_cpu::exec::BlockLimit;
use sake_isa::{Addr64, Bus, Gate};
use sake_ssa::Rounding;
use sake_ssa::ir::{Node, Value};
use sake_ssa::ir::vector::Packed;
use sake_ssa::lift::{Outline, Reach};
use sake_ssa::isa::Isa;
use sake_ssa::x64::lift::{lift, outline, reach};
use sake_ssa::x64::{Block, Effect, Input, State, X64};
use sake_x64::exec::{Exit, completed, fetch_decode, step_inst};
use sake_x64::inst::Inst;
use sake_x64::{Cpu, Reg, Width, XmmReg};

use super::dispatch::Arch;
use super::abi::{put, vector, word};
use super::{Act, Data, Size, Target, abi};
use crate::abi::Bases;

/// レジスタの後の、RFLAGS・FS と GS の基底・MXCSR の欄の番号。
const FLAGS: u32 = 16;
const FS_BASE: u32 = 17;
const GS_BASE: u32 = 18;
const MXCSR: u32 = 19;
/// XMM レジスタの最初の欄の番号 (一つに二つずつ)。
const XMM: u32 = 20;

/// 状態の記憶のバイト数。
pub const STATE_LEN: usize = 496;
const _: () = assert!(abi::slot(X64::SLOTS) == 496 && abi::slot(XMM).is_multiple_of(16), "STATE_LEN と同じにし、XMM は 16 バイトの境に並べる");

/// MXCSR の不正確の印 (PE)。
const INEXACT: u16 = 0x20;

impl Target for X64 {
    type Outs = Chain<Zip<Map<IntoIter<Reg, 16>, fn(Reg) -> Input>, IntoIter<Value, 16>>, Zip<Map<IntoIter<XmmReg, 16>, fn(XmmReg) -> Input>, IntoIter<Value, 16>>>;
    const WORDS: u32 = XMM;
    const SLOTS: u32 = XMM + 2 * 16;
    const TAGS: bool = false;

    ///
    /// 篩型で絞らない: 欄の番号の表の値
    #[flux_rs::spec(fn(Input) -> u32)]
    fn slot(input: Input) -> u32 {
        match input {
            Input::Reg(reg) => u32::from(reg.number()),
            Input::Flags => FLAGS,
            Input::FsBase => FS_BASE,
            Input::GsBase => GS_BASE,
            Input::Mxcsr => MXCSR,
            Input::Xmm(xmm) => XMM.saturating_add(u32::from(xmm.number()).saturating_mul(2)),
        }
    }

    fn outs(state: State) -> Self::Outs {
        let (reg, xmm): (fn(Reg) -> Input, fn(XmmReg) -> Input) = (Input::Reg, Input::Xmm);
        Reg::ALL.into_iter().map(reg).zip(state.regs).chain(XmmReg::ALL.into_iter().map(xmm).zip(state.xmm.map(|xmm| xmm.0)))
    }

    fn act(effect: Effect) -> Act {
        match effect {
            Effect::Load { width, addr } => Act::Load { size: size(width), addr },
            Effect::Store { width, addr, value } => Act::Store { addr, data: Data::One(size(width), value), when: None },
            Effect::LoadVector { addr } => Act::LoadVector { addr },
            Effect::StoreVector { addr, value } => Act::Store { addr, data: Data::Vector(value), when: None },
            Effect::Leave { when } => Act::Leave { when },
        }
    }

    fn packed(op: Packed) -> Packed {
        op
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

    fn rounding(cpu: &Cpu) -> Rounding {
        if cpu.mxcsr.bits() & INEXACT == 0 { Rounding::Exact } else { Rounding::Rounded }
    }

    fn rounds(block: &Block) -> bool {
        block.nodes.iter().any(|node| matches!(node, Node::Input(Input::Mxcsr)))
    }

    fn lift<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit, rounding: Rounding) -> Block {
        lift(bus, start.get(), gate, limit, rounding)
    }

    ///
    /// 篩型で絞らない: 記憶の長さは定数 (docs/flux.md)
    #[flux_rs::spec(fn(&Cpu, Bases) -> [u8; _])]
    fn outline<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Outline<Addr64> {
        outline(bus, start, gate, limit)
    }

    fn encode(cpu: &Cpu, bases: Bases) -> [u8; STATE_LEN] {
        let mut bytes = [0u8; STATE_LEN];
        abi::begin(&mut bytes, cpu.rip, bases);
        for reg in Reg::ALL {
            put(&mut bytes, abi::slot(X64::slot(Input::Reg(reg))), &cpu.reg(reg).to_le_bytes());
        }
        for (index, value) in [(FLAGS, u64::from(cpu.flags.bits())), (FS_BASE, cpu.fs_base), (GS_BASE, cpu.gs_base), (MXCSR, u64::from(cpu.mxcsr.bits()))] {
            put(&mut bytes, abi::slot(index), &value.to_le_bytes());
        }
        for xmm in XmmReg::ALL {
            put(&mut bytes, abi::slot(X64::slot(Input::Xmm(xmm))), &cpu.xmm(xmm).to_le_bytes());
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
        for xmm in XmmReg::ALL {
            next.set_xmm(xmm, vector(bytes, abi::slot(X64::slot(Input::Xmm(xmm))))?);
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
