//! 値・作用・statepoint・ブロック。
//!
//! 値は作った順に番号が付き、どの値も自分より前の値だけを使う。読み出しの値 ([`Node::Load`]) は
//! その作用の後でだけ決まり、作用の値 (番地と書く値) はその作用より前に作った値だけを使う。

use core::ops::Range;

use sake_cpu::inst::Atomicity;

use crate::isa::{Isa, X86};

mod mmx;
mod ops;
mod sse;
pub mod vector;
mod x87;
pub use self::sse::{Arith, Chunk, Float, Span, Vector};
pub use self::mmx::LiftedMmx;
pub use self::ops::{Bin, Un, Wide};
pub use self::vector::{Kind, Lanes, NoVector, V128};
pub use self::x87::{Lifted, Moves, Unit, X87Step};

mod node;
pub use self::node::{Value, EffectId, Input, Node};
pub(crate) use self::node::{position};
mod effect;
pub use self::effect::{Effect};
mod lazy;
pub use self::lazy::{LazyKind, LazyOp, Lazy};
mod block;
pub use self::block::{Block, NodeOf};

/// 命令の後の状態 (statepoint)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// レジスタ ([`Reg::ALL`] の順)。
    pub regs: [Value; 8],
    /// EFLAGS。
    pub flags: Value,
    /// 次の命令のアドレス。
    pub eip: Value,
}

/// 一つの命令: 作用の範囲と、命令の後の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step<M: Isa = X86> {
    /// 作用の表のこの命令の範囲の始め。
    pub first: u32,
    /// 範囲の終わり (含まない)。
    pub end: u32,
    /// 命令の後の状態。
    pub after: M::State,
    /// 命令の作用が不可分な一組か (LOCK)。変換はこれを変えず、前後の読み出しを跨いで使い回さない。
    pub atomicity: Atomicity,
    /// 命令の後の EFLAGS (`after.flags`) を遅延した形でも表せるなら、その形。
    pub lazy: Option<Lazy<M::LazyOp>>,
}

impl<M: Isa> Step<M> {
    /// 命令の作用の番号の範囲。
    ///
    /// # 契約
    /// - 後: `first` から `end` の前までの番号 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn range(&self) -> Range<u32> {
        self.first..self.end
    }

    /// 命令の後の状態。CPU の種類を決めた所で欄 `after` の中を読むには、これを通す (docs/flux.md)。
    ///
    /// # 契約
    /// - 後: 欄 `after` の値 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn after(&self) -> M::State {
        self.after
    }

    /// 命令の後の EFLAGS の遅延した形。[`Step::after`] と同じく、CPU の種類を決めた所ではこれを通す。
    ///
    /// # 契約
    /// - 拒む: 遅延した形で表せなければ `None`
    /// - 後: 欄 `lazy` の値 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn lazy(&self) -> Option<Lazy<M::LazyOp>> {
        self.lazy
    }
}

/// ブロックが終わった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 最後の命令が分岐・呼び出し・復帰だった。次のアドレスは最後の statepoint の EIP。
    Branch,
    /// 次の命令は読めて解読できたが、持ち上げの範囲の外だった (参照実行器か baseline が実行する)。
    Unlifted,
    /// 次の命令は読めないか解読できない (実行すると止まる)。
    Undecodable,
    /// 命令の数の上限に達した。
    Limit,
    /// 次の命令は境界の範囲 (API の入口) にある。
    Gate,
    /// 次の命令は x87 の命令でブロックは MMX の命令を持つか、その逆 (同じレジスタに重なる。次のブロックはこの命令から持ち上げる)。
    Shared,
}
