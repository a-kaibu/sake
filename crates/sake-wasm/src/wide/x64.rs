//! x86-64 のブロックの状態の記憶の並びと、参照実行器 (sake-x64) の状態との行き来。

use core::iter::Zip;

use sake_cpu::Flags;
use sake_cpu::exec::BlockLimit;
use sake_isa::{Addr64, Bus, Gate};
use sake_ssa::ir::Value;
use sake_ssa::lift::Reach;
use sake_ssa::isa::{LazyFlags, Register};
use sake_ssa::x64::lift::{lift, reach};
use sake_ssa::x64::{Block, Effect, Input, State, X64};
use sake_x64::exec::{Exit, completed, fetch_decode, step_inst};
use sake_x64::inst::Inst;
use sake_x64::{Cpu, Reg, Width};

use super::dispatch::Arch;
use super::{Act, Size, Target, abi};
use crate::abi::Bases;

/// レジスタの後の、RFLAGS・FS と GS の基底の欄の番号。
const FLAGS: u32 = 16;
const FS_BASE: u32 = 17;
const GS_BASE: u32 = 18;

/// 状態の記憶のバイト数。
pub const STATE_LEN: usize = 208;
const _: () = assert!(abi::slot(X64::SLOTS) == 208, "STATE_LEN と同じにする");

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
            Effect::Store { width, addr, value } => Act::Store { size: size(width), addr, value },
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
        encode(cpu, bases)
    }

    ///
    /// 篩型で絞らない: 命令の数はどの値でも
    #[flux_rs::spec(fn(&[u8; _], &mut Cpu) -> Option<u64>)]
    fn decode_state(bytes: &[u8; STATE_LEN], cpu: &mut Cpu) -> Option<u64> {
        decode(bytes, cpu)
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

/// 状態の記憶の `offset` から 8 バイトの整数。
///
/// # 契約
/// - 拒む: 範囲が記憶の外なら `None`
/// - 後: リトルエンディアンの 8 バイト
///
/// 篩型で絞らない: 位置はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&[u8; _], u32) -> Option<u64>)]
fn word(bytes: &[u8; STATE_LEN], offset: u32) -> Option<u64> {
    let at = usize::try_from(offset).ok()?;
    bytes.get(at..)?.first_chunk::<8>().map(|word| u64::from_le_bytes(*word))
}

/// 状態の記憶の `offset` へ `data` を書く。
///
/// # 契約
/// - 後: 範囲が記憶の中なら `data` を書く。外なら何もしない
/// - 変える: bytes
///
/// 篩型で絞らない: 位置はどの値でも (外なら何もしない)
#[flux_rs::spec(fn(&mut [u8; _], u32, &[u8]) -> ())]
fn put(bytes: &mut [u8; STATE_LEN], offset: u32, data: &[u8]) {
    let range = usize::try_from(offset).ok().and_then(|at| at.checked_add(data.len()).map(|end| at..end));
    if let Some(slot) = range.and_then(|range| bytes.get_mut(range)) {
        slot.copy_from_slice(data);
    }
}

/// 呼び出しの前の状態の記憶: CPU の状態と、速い経路の表と領域の先頭 (`bases`)。
///
/// # 契約
/// - 後: 命令の数は 0、フラグは遅延していない形の状態の記憶 @test(x64_modules_run_the_same_as_the_reference)
///
/// 篩型で絞らない: 記憶の長さは定数 (docs/flux.md)
#[must_use]
#[flux_rs::spec(fn(&Cpu, Bases) -> [u8; _])]
pub fn encode(cpu: &Cpu, bases: Bases) -> [u8; STATE_LEN] {
    let mut bytes = [0u8; STATE_LEN];
    put(&mut bytes, abi::NEXT, &cpu.rip.to_le_bytes());
    put(&mut bytes, abi::TLB_BASE, &bases.tlb.to_le_bytes());
    put(&mut bytes, abi::REGION_BASE, &bases.region.to_le_bytes());
    for reg in Reg::ALL {
        put(&mut bytes, abi::slot(X64::slot(Input::Reg(reg))), &cpu.reg(reg).to_le_bytes());
    }
    for (index, value) in [(FLAGS, u64::from(cpu.flags.bits())), (FS_BASE, cpu.fs_base), (GS_BASE, cpu.gs_base)] {
        put(&mut bytes, abi::slot(index), &value.to_le_bytes());
    }
    bytes
}

/// 呼び出しの後の状態の記憶を `cpu` へ写し、実行した命令の数を返す。
///
/// # 契約
/// - 拒む: 遅延したフラグの演算の番号が知らないものか、RFLAGS が 32 ビットに収まらなければ `None`
/// - 後: 汎用レジスタ・RIP・RFLAGS (遅延していれば作る) を写す。他の状態は変えない @test(x64_modules_run_the_same_as_the_reference)
/// - 変える: cpu
/// - 失敗: 何も変えない @test(an_unknown_lazy_code_changes_nothing)
///
/// 篩型で絞らない: 命令の数はどの値でも
#[flux_rs::spec(fn(&[u8; _], &mut Cpu) -> Option<u64>)]
pub fn decode(bytes: &[u8; STATE_LEN], cpu: &mut Cpu) -> Option<u64> {
    let steps = word(bytes, abi::STEPS)?;
    let mut next = *cpu;
    next.rip = word(bytes, abi::NEXT)?;
    for reg in Reg::ALL {
        next.set_reg(reg, word(bytes, abi::slot(X64::slot(Input::Reg(reg))))?);
    }
    let stored = u32::try_from(word(bytes, abi::slot(FLAGS))?).ok()?;
    // 番号の欄の後の 4 バイトは表の先頭。
    let code = u32::try_from(word(bytes, abi::LAZY_OP)? & u64::from(u32::MAX)).ok()?;
    let flags = match code {
        0 => stored,
        code => <<X64 as sake_ssa::isa::Isa>::LazyOp as LazyFlags>::from_code(code)?.flags(word(bytes, abi::LAZY_A)?, word(bytes, abi::LAZY_B)?, stored),
    };
    next.flags = Flags::from_bits(flags);
    *cpu = next;
    Some(steps)
}
