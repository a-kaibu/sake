//! Arm64 の持ち上げ: 命令の列 (sake-arm64 の解読) から一つのブロックを作る。
//!
//! 持ち上げない命令の前でブロックを終える ([`Stop`])。その命令は参照実行器が実行する。

use alloc::vec::Vec;

use sake_arm64::{Index, Vreg};
use sake_arm64::exec::{fetch_decode, fixed};
use sake_arm64::inst::{Branch, Data, Inst, JumpKind, Memory, System, SystemRegister, WritableRegister};
use sake_cpu::exec::BlockLimit;
use sake_cpu::inst::Atomicity;
use sake_isa::{Addr64, Bus, Gate};

use crate::build::Builder;
use crate::exact::{Rounding, Settled};
use crate::ir::{Node, Step, Stop, V128, Value};
use crate::lift::{Ending, Outline, Reach, outlined, walk};

use super::exec::{ArmExec, Now};
use super::flags::Flags;
use super::{Arm64, Block, Input, State, float, lanes, vector_memory};

/// 作っている途中のブロック。
struct Lifter {
    b: Builder<Arm64>,
    now: Now,
    settled: Settled,
    steps: Vec<Step<Arm64>>,
}

/// 完了すれば続く命令の区切り。
const fn inside(lifted: bool) -> Reach {
    if lifted { Reach::Inside } else { Reach::Before(Stop::Unlifted) }
}

/// 命令 `inst` が、作りかけのブロックに入るか。持ち上げと、翻訳する前に参照実行器で走らせる区切り (sake-wasm) が同じ答えを使う。
///
/// # 契約
/// - 後: 持ち上げない命令なら Before(Unlifted)、分岐なら Last、それ以外は Inside @test(the_arm64_reach_is_where_the_lifter_ends)
#[must_use]
pub const fn reach(inst: Inst) -> Reach {
    match inst {
        Inst::Branch(_) => Reach::Last,
        Inst::Data(Data::Crc { .. })
        | Inst::System(
            System::ZeroBlock(_) | System::InvalidateCode(_) | System::Write { reg: WritableRegister::FloatControl, .. },
        )
        | Inst::SupervisorCall(_)
        | Inst::Breakpoint(_) => Reach::Before(Stop::Unlifted),
        Inst::Vector(inst) => inside(lanes::lifted(inst)),
        Inst::Float(inst) => inside(float::lifted(inst)),
        Inst::VectorMemory(inst) => inside(vector_memory::lifted(inst)),
        Inst::System(System::Read { reg, .. }) => match reg {
            SystemRegister::Nzcv | SystemRegister::Tpidr | SystemRegister::TpidrRo | SystemRegister::FloatControl | SystemRegister::FloatStatus => Reach::Inside,
            SystemRegister::Counter
            | SystemRegister::CacheType
            | SystemRegister::ZeroBlock
            | SystemRegister::CounterFrequency => {
                if fixed(reg).is_some() { Reach::Inside } else { Reach::Before(Stop::Unlifted) }
            }
        },
        Inst::Data(
            Data::Address { .. }
            | Data::AddSub { .. }
            | Data::AddSubCarry { .. }
            | Data::Logic { .. }
            | Data::MoveWide { .. }
            | Data::Bitfield { .. }
            | Data::Extract { .. }
            | Data::ShiftBy { .. }
            | Data::Divide { .. }
            | Data::Unary { .. }
            | Data::MultiplyAdd { .. }
            | Data::MultiplyAddLong { .. }
            | Data::MultiplyHigh { .. }
            | Data::Select { .. }
            | Data::Compare { .. },
        )
        | Inst::Memory(_)
        | Inst::Arrange(_)
        | Inst::System(
            System::Hint(_)
            | System::Barrier(_)
            | System::ClearExclusive
            | System::DataCache { .. }
            | System::Write { reg: WritableRegister::Nzcv | WritableRegister::Tpidr | WritableRegister::FloatStatus, .. },
        ) => Reach::Inside,
    }
}

/// 命令が、前後の読み書きの順序を保つか、読んで書き換える一組が不可分か。
///
/// # 契約
/// - 後: 順序つき・排他・不可分のアクセスと壁なら Locked、他は Plain @test(arm64_loads_are_not_reused_across_ordered_accesses)
const fn atomicity(inst: Inst) -> Atomicity {
    match inst {
        Inst::Memory(
            Memory::LoadAcquire { .. }
            | Memory::StoreRelease { .. }
            | Memory::LoadExclusive { .. }
            | Memory::LoadExclusivePair { .. }
            | Memory::StoreExclusive { .. }
            | Memory::StoreExclusivePair { .. }
            | Memory::Atomic { .. }
            | Memory::CompareSwap { .. }
            | Memory::CompareSwapPair { .. },
        )
        | Inst::System(System::Barrier(_)) => Atomicity::Locked,
        Inst::Memory(Memory::Load { .. } | Memory::Store { .. } | Memory::LoadPair { .. } | Memory::StorePair { .. })
        | Inst::System(
            System::Hint(_)
            | System::ClearExclusive
            | System::Read { .. }
            | System::Write { .. }
            | System::ZeroBlock(_)
            | System::DataCache { .. }
            | System::InvalidateCode(_),
        )
        | Inst::Data(_)
        | Inst::Branch(_)
        | Inst::Vector(_)
        | Inst::Arrange(_)
        | Inst::Float(_)
        | Inst::VectorMemory(_)
        | Inst::SupervisorCall(_)
        | Inst::Breakpoint(_) => Atomicity::Plain,
    }
}

impl Lifter {
    /// 番地 `pc` の命令 `inst` を足す。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令か、番号が 32 ビットに収まらなくなれば偽 (何も足さない)
    /// - 後: 命令の作用と、命令の後の statepoint を足す @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, Inst, u64) -> bool)]
    fn instruction(&mut self, inst: Inst, pc: u64) -> bool {
        let mark = self.b.mark();
        let mut exec = ArmExec { b: &mut self.b, now: self.now, pc, store: None, settled: &mut self.settled };
        let next = exec.execute(inst);
        let (now, store) = (exec.now, exec.store);
        let Some((next, first, end)) = self.b.close(mark, next, store) else { return false };
        self.now = now;
        let after = State { x: now.x, sp: now.sp, nzcv: now.flags.value, tpidr: now.tpidr, held: now.held, status: now.status, v: now.v, pc: next };
        self.steps.push(Step { first, end, after, atomicity: atomicity(inst), lazy: now.flags.lazy });
        true
    }
}

/// `start` から始まる一つのブロック。命令は `bus` から命令として読む。浮動小数点の計算は、不正確の印が `rounding` の仮定どおりのときに
/// ブロックの中で終わる。仮定が外れても、命令の前で抜けるか、参照実行器と同じ値と印になる。
///
/// # 契約
/// - 後: `start` からの命令の列を参照実行器と同じ意味のブロックにしたもの。分岐の後か、持ち上げない命令・解読できない命令・`gate` の入口・`limit` の命令の数の手前で終わる @test(arm64_blocks_and_their_rewrites_match_the_reference)
/// - 変える: bus
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ空のブロック)
#[flux_rs::spec(fn<B>(&mut B, u64, Option<Gate<Addr64>>, BlockLimit, Rounding) -> Block)]
pub fn lift<B: Bus<Addr64>>(bus: &mut B, start: u64, gate: Option<Gate<Addr64>>, limit: BlockLimit, rounding: Rounding) -> Block {
    let mut b = Builder::<Arm64>::default();
    let mut input = |input| b.push(Node::Input(input));
    let mut x = [Value(0); 31];
    for (slot, index) in x.iter_mut().zip((0..=30).filter_map(Index::new)) {
        *slot = input(Input::X(index));
    }
    let mut v = [V128(Value(0)); 32];
    for (slot, reg) in v.iter_mut().zip((0..32).map(Vreg::new)) {
        *slot = V128(input(Input::V(reg)));
    }
    let now = Now {
        x,
        sp: input(Input::Sp),
        flags: Flags::new(input(Input::Nzcv)),
        tpidr: input(Input::Tpidr),
        tpidrro: input(Input::TpidrRo),
        held: [input(Input::HeldAddr), input(Input::HeldBytes)],
        status: input(Input::FloatStatus),
        control: input(Input::FloatControl),
        v,
        sp_aligned: false,
    };
    let mut lifter = Lifter { b, now, settled: Settled::new(rounding), steps: Vec::new() };
    let (end, stop) = walk(Addr64::new(start), gate, limit, |pc| {
        let inst = fetch_decode(bus, pc.get()).map_err(|_| Stop::Undecodable)?;
        let last = match reach(inst) {
            Reach::Before(stop) => return Err(stop),
            Reach::Last => true,
            Reach::Inside => false,
        };
        if lifter.instruction(inst, pc.get()) { Ok((pc.wrapping_add(4), last)) } else { Err(Stop::Unlifted) }
    });
    Block { start, end: end.get(), nodes: lifter.b.nodes, effects: lifter.b.effects, steps: lifter.steps, stop }
}

/// `start` からのブロックの外形。引数は [`lift`] と同じ (不正確の印の仮定は外形を変えない)。
///
/// # 契約
/// - 後: 同じ引数の lift のブロックと、先頭・終わり・命令の数が等しく、targets はその最後の番地の取りうる番地を全て含む (レジスタへの分岐なら空) @test(an_arm64_outline_agrees_with_the_lifted_block)
/// - 変える: bus
pub fn outline<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Outline<Addr64> {
    outlined(start, gate, limit, |pc| {
        let inst = fetch_decode(bus, pc.get()).map_err(|_| Stop::Undecodable)?;
        let ending = match (reach(inst), inst) {
            (Reach::Before(stop), _) => return Err(stop),
            (Reach::Inside, _) => None,
            (Reach::Last, Inst::Branch(Branch::Always { link: true, offset })) => Some(Ending::Call(pc.wrapping_add(offset))),
            (Reach::Last, Inst::Branch(Branch::Always { link: false, offset })) => Some(Ending::Jump(pc.wrapping_add(offset))),
            (Reach::Last, Inst::Branch(Branch::If { offset, .. } | Branch::Compare { offset, .. } | Branch::Test { offset, .. })) => Some(Ending::Fork(pc.wrapping_add(offset))),
            (Reach::Last, Inst::Branch(Branch::Register { kind: JumpKind::Return, .. })) => Some(Ending::Return),
            (Reach::Last, _) => Some(Ending::Elsewhere),
        };
        Ok((pc.wrapping_add(4), ending))
    })
}
