//! 64 ビットの x86 (sake-x64) のブロック: 値は 64 ビットの一語。
//!
//! 32 ビットの x86 との違いは、値の幅とレジスタの数のほかに、命令が完了しない時の扱いである。64 ビットの x86 では、
//! 一つのアクセスが失敗する理由 (正準でない番地の #GP・#SS、頁の例外) も、失敗までに残る変化も命令によって違う。ブロックは
//! 理由を持たず、完了しない命令の前の状態で終わり ([`Effect::Leave`] か、できないアクセス)、呼び出し側が参照実行器で
//! その命令を実行して、正しい理由を得る。

use core::array::IntoIter;
use core::iter::{Chain, Map};

use alloc::format;
use alloc::string::String;

use sake_cpu::Flags;
use sake_x64::alu;
use sake_x64::{Reg, Width, XmmReg};

use crate::build::Breadth;
use crate::ir::vector::Packed;
use crate::ir::{EffectId, Kind, LazyKind, LazyOp, Value, V128};
use crate::isa::{Action, Entry, Isa, LazyFlags, Operands, Read, Seen, Statepoint};

mod arith;
mod eval;
mod exec;
mod float;
pub mod lift;
mod sse;

/// 64 ビットの x86。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X64;

impl Isa for X64 {
    type Word = u64;
    type Input = Input;
    type State = State;
    type Effect = Effect;
    type LazyOp = LazyOp<Width>;
    type Lanes = Packed;
}

/// 128 ビットの値のバイト数。
const VECTOR_BYTES: u32 = 16;

/// 64 ビットの x86 のブロック。
pub type Block = crate::ir::Block<X64>;

/// ブロックの入口の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    /// 汎用レジスタ。
    Reg(Reg),
    /// RFLAGS (上の 32 ビットは 0)。
    Flags,
    /// FS の基底。
    FsBase,
    /// GS の基底。
    GsBase,
    /// MXCSR。ブロックは変えない。
    Mxcsr,
    /// XMM レジスタ。
    Xmm(XmmReg),
}

impl Entry for Input {
    const FLAGS: Input = Input::Flags;
    type All = Chain<Chain<Map<IntoIter<Reg, 16>, fn(Reg) -> Input>, IntoIter<Input, 4>>, Map<IntoIter<XmmReg, 16>, fn(XmmReg) -> Input>>;

    fn all() -> Self::All {
        let (reg, xmm): (fn(Reg) -> Input, fn(XmmReg) -> Input) = (Input::Reg, Input::Xmm);
        Reg::ALL.into_iter().map(reg).chain([Input::Flags, Input::FsBase, Input::GsBase, Input::Mxcsr]).chain(XmmReg::ALL.into_iter().map(xmm))
    }

    fn name(self) -> String {
        match self {
            Input::Reg(reg) => format!("{reg:?}").to_ascii_lowercase(),
            Input::Flags => String::from("flags"),
            Input::FsBase => String::from("fs"),
            Input::GsBase => String::from("gs"),
            Input::Mxcsr => String::from("mxcsr"),
            Input::Xmm(xmm) => format!("xmm{}", xmm.number()),
        }
    }

    fn kind(self) -> Kind {
        match self {
            Input::Reg(_) | Input::Flags | Input::FsBase | Input::GsBase | Input::Mxcsr => Kind::Word,
            Input::Xmm(_) => Kind::Vector,
        }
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
    /// XMM レジスタ (番号の順)。
    pub xmm: [V128; 16],
}

/// [`State`] の値のうち、一語の数 (その後に XMM が並ぶ)。
const WORDS: usize = 18;

impl Statepoint for State {
    type Values = Chain<Chain<IntoIter<Value, 16>, IntoIter<Value, 2>>, IntoIter<Value, 16>>;

    fn values(self) -> Self::Values {
        self.regs.into_iter().chain([self.flags, self.rip]).chain(self.xmm.map(|xmm| xmm.0))
    }

    fn flags(self) -> Value {
        self.flags
    }

    fn next(self) -> Value {
        self.rip
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { regs: self.regs.map(&mut map), flags: map(self.flags), rip: map(self.rip), xmm: self.xmm.map(|xmm| xmm.map(&mut map)) }
    }

    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(usize) -> Kind)]
    fn operand(at: usize) -> Kind {
        if at < WORDS { Kind::Word } else { Kind::Vector }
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
    /// 16 バイトの読み出し (128 ビットの値)。
    LoadVector {
        /// 番地。
        addr: Value,
    },
    /// 16 バイトの書き込み。命令の最後の作用。
    StoreVector {
        /// 番地。
        addr: Value,
        /// 値。
        value: V128,
    },
    /// 条件が 0 でなければ、命令は完了しない (割り算の例外、正準でない分岐先、揃っていない番地)。
    Leave {
        /// 0 でなければ完了しない。
        when: Value,
    },
}

impl Action for Effect {
    type Operands = Operands<2>;

    fn operands(self) -> Self::Operands {
        let used = match self {
            Effect::Load { width: _, addr } | Effect::LoadVector { addr } => [Some(addr), None],
            Effect::StoreVector { addr, value } => [Some(addr), Some(value.0)],
            Effect::Store { width: _, addr, value } => [Some(addr), Some(value)],
            Effect::Leave { when } => [Some(when), None],
        };
        used.into_iter().flatten()
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> Effect {
        match self {
            Effect::Load { width, addr } => Effect::Load { width, addr: map(addr) },
            Effect::Store { width, addr, value } => Effect::Store { width, addr: map(addr), value: map(value) },
            Effect::LoadVector { addr } => Effect::LoadVector { addr: map(addr) },
            Effect::StoreVector { addr, value } => Effect::StoreVector { addr: map(addr), value: value.map(map) },
            Effect::Leave { when } => Effect::Leave { when: map(when) },
        }
    }

    fn renumber(self, _map: impl FnOnce(EffectId) -> Option<EffectId>) -> Option<Effect> {
        Some(self)
    }

    fn yields(self) -> bool {
        matches!(self, Effect::Load { .. } | Effect::LoadVector { .. })
    }

    fn kind(self) -> Kind {
        match self {
            Effect::LoadVector { .. } => Kind::Vector,
            Effect::Load { .. } | Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. } => Kind::Word,
        }
    }

    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, at: usize) -> Kind {
        match (self, at) {
            (Effect::StoreVector { .. }, 1) => Kind::Vector,
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. }, _) => Kind::Word,
        }
    }

    fn writes_memory(self) -> bool {
        matches!(self, Effect::Store { .. } | Effect::StoreVector { .. })
    }

    fn read(self) -> Option<Read> {
        match self {
            Effect::Load { width, addr } => Some(Read { addr, bytes: u32::from(width.bytes()) }),
            Effect::LoadVector { addr } => Some(Read { addr, bytes: VECTOR_BYTES }),
            Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. } => None,
        }
    }

    fn same_kind(&self, other: &Effect) -> bool {
        match (*self, *other) {
            (Effect::Load { width: a, .. }, Effect::Load { width: b, .. }) | (Effect::Store { width: a, .. }, Effect::Store { width: b, .. }) => a == b,
            (Effect::Leave { .. }, Effect::Leave { .. }) | (Effect::LoadVector { .. }, Effect::LoadVector { .. }) | (Effect::StoreVector { .. }, Effect::StoreVector { .. }) => true,
            (Effect::Load { .. } | Effect::Store { .. } | Effect::LoadVector { .. } | Effect::StoreVector { .. } | Effect::Leave { .. }, _) => false,
        }
    }

    ///
    /// 篩型で絞らない: 読んだビットの数は幅の表の値で、作用ごとの場合分けは一つの篩型に書けない
    #[flux_rs::spec(fn(Self) -> u32)]
    fn loaded_bits(self) -> u32 {
        match self {
            Effect::Load { width, addr: _ } => width.bits(),
            Effect::LoadVector { .. } => u128::BITS,
            Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. } => Width::W64.bits(),
        }
    }

    ///
    /// 篩型で絞らない: 使う値の位置はどの値でも (外なら全てのビット)
    #[flux_rs::spec(fn(Self, usize) -> Seen)]
    fn seen(self, at: usize) -> Seen {
        match (self, at) {
            (Effect::Store { width, addr: _, value: _ }, 1) => Seen::Low(width.bits()),
            (Effect::Leave { when: _ }, _) => Seen::NonZero,
            (Effect::StoreVector { .. }, 1) => Seen::Low(u128::BITS),
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. } | Effect::StoreVector { .. }, _) => Seen::Low(Width::W64.bits()),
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
