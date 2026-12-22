//! 64 ビットの x86 (sake-x64) のブロック: 値は 64 ビットの一語。
//!
//! 32 ビットの x86 との違いは、値の幅とレジスタの数のほかに、命令が完了しない時の扱いである。64 ビットの x86 では、
//! 一つのアクセスが失敗する理由 (正準でない番地の #GP・#SS、頁の例外) も、失敗までに残る変化も命令によって違う。ブロックは
//! 理由を持たず、完了しない命令の前の状態で終わり ([`Effect::Leave`] か、できないアクセス)、呼び出し側が参照実行器で
//! その命令を実行して、正しい理由を得る。

use core::array::IntoIter;
use core::iter::Chain;

use sake_cpu::Flags;
use sake_x64::alu;
use sake_x64::{Reg, Width};

use crate::build::Breadth;
use crate::ir::{EffectId, LazyKind, LazyOp, Value};
use crate::isa::{Action, Isa, LazyFlags, Operands, Read, Register, Seen, Statepoint};

mod arith;
pub mod eval;
mod exec;
pub mod lift;

/// 64 ビットの x86。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X64;

impl Isa for X64 {
    type Word = u64;
    type Input = Input;
    type State = State;
    type Effect = Effect;
    type LazyOp = LazyOp<Width>;
}

/// 64 ビットの x86 のブロック。
pub type Block = crate::ir::Block<X64>;

/// ブロックの入口の状態。
pub type Input = crate::ir::Input<Reg>;

impl Register for Reg {
    type All = IntoIter<Reg, 16>;

    fn all() -> Self::All {
        Reg::ALL.into_iter()
    }
}

/// 命令の後の状態 (statepoint)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// レジスタ ([`Reg::ALL`] の順)。
    pub regs: [Value; 16],
    /// RFLAGS。
    pub flags: Value,
    /// 次の命令の番地。
    pub rip: Value,
}

impl Statepoint for State {
    type Values = Chain<IntoIter<Value, 16>, IntoIter<Value, 2>>;

    fn values(self) -> Self::Values {
        self.regs.into_iter().chain([self.flags, self.rip])
    }

    fn flags(self) -> Value {
        self.flags
    }

    fn next(self) -> Value {
        self.rip
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { regs: self.regs.map(&mut map), flags: map(self.flags), rip: map(self.rip) }
    }
}

/// 作用。番地はセグメントの基底を足した後の 64 ビットの値で、正準でない番地や頁の無い番地のアクセスはできず、命令は完了しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 読み出し。値は 0 で広げる。
    Load {
        /// 幅。
        width: Width,
        /// 番地。
        addr: Value,
    },
    /// 書き込み。命令の最後の作用。
    Store {
        /// 幅。
        width: Width,
        /// 番地。
        addr: Value,
        /// 値 (幅に切り詰めて書く)。
        value: Value,
    },
    /// 条件が 0 でなければ、命令は完了しない (割り算の例外、正準でない分岐先)。
    Leave {
        /// 0 でなければ完了しない。
        when: Value,
    },
}

impl Action for Effect {
    type Operands = Operands<2>;

    fn operands(self) -> Self::Operands {
        let used = match self {
            Effect::Load { width: _, addr } => [Some(addr), None],
            Effect::Store { width: _, addr, value } => [Some(addr), Some(value)],
            Effect::Leave { when } => [Some(when), None],
        };
        used.into_iter().flatten()
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> Effect {
        match self {
            Effect::Load { width, addr } => Effect::Load { width, addr: map(addr) },
            Effect::Store { width, addr, value } => Effect::Store { width, addr: map(addr), value: map(value) },
            Effect::Leave { when } => Effect::Leave { when: map(when) },
        }
    }

    fn renumber(self, _map: impl FnOnce(EffectId) -> Option<EffectId>) -> Option<Effect> {
        Some(self)
    }

    fn yields(self) -> bool {
        matches!(self, Effect::Load { .. })
    }

    fn writes_memory(self) -> bool {
        matches!(self, Effect::Store { .. })
    }

    fn read(self) -> Option<Read> {
        match self {
            Effect::Load { width, addr } => Some(Read { addr, bytes: u32::from(width.bytes()) }),
            Effect::Store { .. } | Effect::Leave { .. } => None,
        }
    }

    ///
    /// 篩型で絞らない: 作用の並びの約束は列の全体の性質で、篩型に書けない
    #[flux_rs::spec(fn<I>(&[Self], I) -> bool)]
    fn ordered<'a, I: Iterator<Item = &'a [Effect]>>(_all: &'a [Effect], mut instructions: I) -> bool {
        // 書いた後に命令が止まらないように、書き込みは命令の最後の作用だけ。
        instructions.all(|effects| !effects.iter().rev().skip(1).any(|effect| effect.writes_memory()))
    }

    fn same_kind(&self, other: &Effect) -> bool {
        match (*self, *other) {
            (Effect::Load { width: a, .. }, Effect::Load { width: b, .. }) | (Effect::Store { width: a, .. }, Effect::Store { width: b, .. }) => a == b,
            (Effect::Leave { .. }, Effect::Leave { .. }) => true,
            (Effect::Load { .. } | Effect::Store { .. } | Effect::Leave { .. }, _) => false,
        }
    }

    ///
    /// 篩型で絞らない: 読んだビットの数は幅の表の値で、作用ごとの場合分けは一つの篩型に書けない
    #[flux_rs::spec(fn(Self) -> u32)]
    fn loaded_bits(self) -> u32 {
        match self {
            Effect::Load { width, addr: _ } => width.bits(),
            Effect::Store { .. } | Effect::Leave { .. } => Width::W64.bits(),
        }
    }

    ///
    /// 篩型で絞らない: 使う値の位置はどの値でも (外なら全てのビット)
    #[flux_rs::spec(fn(Self, usize) -> Seen)]
    fn seen(self, at: usize) -> Seen {
        match (self, at) {
            (Effect::Store { width, addr: _, value: _ }, 1) => Seen::Low(width.bits()),
            (Effect::Leave { when: _ }, _) => Seen::NonZero,
            (Effect::Load { .. } | Effect::Store { .. }, _) => Seen::Low(Width::W64.bits()),
        }
    }
}

impl Breadth for Width {
    ///
    /// 篩型で絞らない: 幅の表の値
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32 {
        self.bits()
    }
}

impl LazyOp<Width> {
    /// 遅延したフラグを作った RFLAGS: `prior` の決めないビットはそのまま、決めるビットは参照実行器の alu の値。
    ///
    /// # 契約
    /// - 後: `prior` の defines の外のビットと、sake-x64 の alu (add・sub・logic、引数は幅に切る) の状態フラグの defines のビットを合わせた値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: フラグの値と引数は任意のビットの並び
    #[must_use]
    #[flux_rs::spec(fn(LazyOp<Width>, u64, u64, u32) -> u32)]
    pub const fn apply(self, a: u64, b: u64, prior: u32) -> u32 {
        let update = match self.kind {
            LazyKind::Add => alu::add(self.width, a, b, false).1,
            LazyKind::Sub => alu::sub(self.width, a, b, false).1,
            LazyKind::Logic => alu::logic(self.width, a).1,
        };
        let defined = update.within(self.defines()).apply(Flags::from_bits(prior)).bits();
        (prior & !self.defines()) | (defined & self.defines())
    }
}

/// 遅延したフラグの演算の幅 (番号の順)。
const WIDTHS: [Width; 4] = [Width::W8, Width::W16, Width::W32, Width::W64];

impl LazyFlags for LazyOp<Width> {
    ///
    /// 篩型で絞らない: 上限は番号の表で決まる
    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32 {
        let kind: u32 = match self.kind {
            LazyKind::Add => 1,
            LazyKind::Sub => 9,
            LazyKind::Logic => 17,
        };
        let width: u32 = match (self.width, self.keeps_carry) {
            (Width::W8, false) => 0,
            (Width::W8, true) => 1,
            (Width::W16, false) => 2,
            (Width::W16, true) => 3,
            (Width::W32, false) => 4,
            (Width::W32, true) => 5,
            (Width::W64, false) => 6,
            (Width::W64, true) => 7,
        };
        kind.wrapping_add(width)
    }

    ///
    /// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    fn from_code(code: u32) -> Option<Self> {
        [LazyKind::Add, LazyKind::Sub, LazyKind::Logic]
            .into_iter()
            .flat_map(|kind| WIDTHS.into_iter().flat_map(move |width| [false, true].into_iter().map(move |keeps_carry| LazyOp { kind, width, keeps_carry })))
            .find(|op| op.code() == code)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn defines(self) -> u32 {
        LazyOp::defines(self)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u64, u64, u32) -> u32)]
    fn flags(self, a: u64, b: u64, prior: u32) -> u32 {
        self.apply(a, b, prior)
    }

    fn keeps_some(self) -> bool {
        self.keeps_carry
    }
}
