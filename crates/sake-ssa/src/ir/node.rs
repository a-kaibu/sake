//! 値と作用の番号、入力、値のノード。

use sake_num::Clamped;
use sake_cpu::Reg;
use super::{Bin, NoVector, Un, Wide};

/// 値の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Value(pub u32);

impl Value {
    /// 値の表の位置。
    ///
    /// # 契約
    /// - 後: 値の表の位置 (番号をそのまま。収まらなければ usize::MAX で、どの表の外にもなる) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn index(self) -> usize {
        position(self.0)
    }

    /// 値の表の位置 `at` の値の番号。32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 位置 `at` の値の番号 (`index` で `at` に戻る) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn at(at: usize) -> Option<Value> {
        u32::try_from(at).ok().map(Value)
    }
}

/// 作用の番号 (ブロックの作用の列の位置)。値の番号 [`Value`] とも定数とも混ざらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(pub u32);

impl EffectId {
    /// 作用の列の位置。
    ///
    /// # 契約
    /// - 後: 作用の列の位置 (番号をそのまま。収まらなければ usize::MAX で、どの列の外にもなる) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn index(self) -> usize {
        position(self.0)
    }

    /// 作用の列の位置 `at` の番号。32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 位置 `at` の作用の番号 (`index` で `at` に戻る) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn at(at: usize) -> Option<EffectId> {
        u32::try_from(at).ok().map(EffectId)
    }
}

/// 32 ビットの番号の、表の位置。sake の動く機械 (32・64 ビット) では必ず収まる。収まらない機械では usize::MAX
/// になり、どの表の外にもなる (表を引く `get` が `None` を返す)。番号から位置への変換はここだけ。
///
/// # 契約
/// - 後: 番号 `number` の位置 (収まらなければ usize::MAX) @test(lifted_blocks_and_their_rewrites_match_the_reference)
pub(crate) fn position(number: u32) -> usize {
    usize::clamped(number)
}

/// 32 ビットの x86 のブロックの入口の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Input {
    /// レジスタ。
    Reg(Reg),
    /// EFLAGS。
    Flags,
    /// FS の基底。
    FsBase,
    /// GS の基底。
    GsBase,
}

/// 一つの値。`W` は一語、`I` は入口の状態、`V` は 128 ビットの値の演算 (既定は 32 ビットの x86)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node<W = u32, I = Input, V = NoVector> {
    /// 定数。
    Const(W),
    /// ブロックの入口の状態。
    Input(I),
    /// 作用 (番号) が読んだ値。
    Load(EffectId),
    /// 二項演算。
    Bin(Bin, Value, Value),
    /// 単項演算。
    Un(Un, Value),
    /// 条件 (0 でなければ成り立つ) で選ぶ。
    Select(Value, Value, Value),
    /// 二語を一語で割る (上位、下位、除数)。
    Wide(Wide, Value, Value, Value),
    /// 128 ビットの値を作るか使う演算。
    Packed(V),
}

impl<W, I, V> Node<W, I, V> {
    /// 定数なら、その数。
    ///
    /// # 契約
    /// - 拒む: 定数でなければ `None`
    /// - 後: 定数の数 @test(an_outline_agrees_with_the_lifted_block)
    #[must_use]
    pub fn constant(self) -> Option<W> {
        match self {
            Node::Const(k) => Some(k),
            Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => None,
        }
    }
}
