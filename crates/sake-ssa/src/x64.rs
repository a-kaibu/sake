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

use crate::ir::vector::Packed;
use crate::ir::{Kind, LazyKind, LazyOp, Value, V128};
use crate::isa::{Entry, Isa, LazyFlags, Statepoint};

mod arith;
mod eval;
mod exec;
mod float;
pub mod lazy;
pub mod lift;
mod sse;

mod effect;
pub use self::effect::{Effect};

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
    const FLAG_INDEX: usize = 16;
    const FLAG_LAYOUT: crate::isa::FlagLayout = crate::isa::FlagLayout::X86;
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

    fn operand(at: usize) -> Kind {
        if at < WORDS { Kind::Word } else { Kind::Vector }
    }
}

impl LazyOp<Width> {
    /// 遅延したフラグを作った RFLAGS: `prior` の決めないビットはそのまま、決めるビットは参照実行器の alu の値。
    ///
    /// # 契約
    /// - 後: `prior` の defines の外のビットと、sake-x64 の alu (add・sub・logic、引数は幅に切る) の状態フラグの defines のビットを合わせた値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub const fn apply(self, sake_isa::Operands { a, b }: sake_isa::Operands<u64>, prior: u32) -> u32 {
        let carry = prior & Flags::CF != 0;
        let update = match self.kind {
            LazyKind::Add => alu::add(self.width, sake_isa::Operands { a, b }, false).1,
            LazyKind::Sub => alu::sub(self.width, sake_isa::Operands { a, b }, false).1,
            LazyKind::Logic => alu::logic(self.width, a).1,
            LazyKind::Adc => alu::add(self.width, sake_isa::Operands { a, b }, carry).1,
            LazyKind::Sbb => alu::sub(self.width, sake_isa::Operands { a, b }, carry).1,
            // シフトの回数 b は 0 でない契約 (0 ならフラグを変えないので遅延の形にならない)。
            LazyKind::Shl => alu::shift(alu::Shift::Shl, self.width, a, sake_cpu::alu::low32(b), Flags::from_bits(prior)).1,
            LazyKind::Shr => alu::shift(alu::Shift::Shr, self.width, a, sake_cpu::alu::low32(b), Flags::from_bits(prior)).1,
            LazyKind::Sar => alu::shift(alu::Shift::Sar, self.width, a, sake_cpu::alu::low32(b), Flags::from_bits(prior)).1,
        };
        let defined = update.within(self.defines()).apply(Flags::from_bits(prior)).bits();
        (prior & !self.defines()) | (defined & self.defines())
    }
}

/// 遅延したフラグの演算の幅 (番号の順)。
const WIDTHS: [Width; 4] = [Width::W8, Width::W16, Width::W32, Width::W64];

impl LazyFlags for LazyOp<Width> {
    fn recipe(self) -> crate::isa::FlagRecipe {
        crate::isa::FlagRecipe::X86(self.kind, self.width.bits())
    }

    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32 {
        let kind: u32 = match self.kind {
            LazyKind::Add => 1,
            LazyKind::Sub => 9,
            LazyKind::Logic => 17,
            LazyKind::Adc => 25,
            LazyKind::Sbb => 33,
            LazyKind::Shl => 41,
            LazyKind::Shr => 49,
            LazyKind::Sar => 57,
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

    /// [`LazyFlags::code`] の逆。番号は種類ごとに 8 個で、幅、上位の保持の順に並ぶので、探さずに引く
    /// (翻訳したコードがフラグを計算させるたびに通る)。
    fn from_code(code: u32) -> Option<Self> {
        let at = code.checked_sub(1)?;
        let kind = *[LazyKind::Add, LazyKind::Sub, LazyKind::Logic, LazyKind::Adc, LazyKind::Sbb, LazyKind::Shl, LazyKind::Shr, LazyKind::Sar].get(usize::try_from(at >> 3).ok()?)?;
        let width = *WIDTHS.get(usize::try_from((at >> 1) & 3).ok()?)?;
        Some(LazyOp { kind, width, keeps_carry: at & 1 == 1 })
    }

    fn defines(self) -> u32 {
        LazyOp::defines(self)
    }

    fn flags(self, sake_isa::Operands { a, b }: sake_isa::Operands<u64>, prior: u32) -> u32 {
        self.apply(sake_isa::Operands { a, b }, prior)
    }

    fn keeps_some(self) -> bool {
        self.keeps_carry
    }
}
