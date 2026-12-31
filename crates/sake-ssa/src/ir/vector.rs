//! 128 ビットの値 (v128) の演算。
//!
//! 一語の値と同じ番号の表に [`Node::Packed`](super::Node::Packed) として置き、番号の種類 ([`Kind`]) を
//! [`Block::well_formed`](super::Block::well_formed) が確かめる。使う側の型は [`V128`] で、一語の値と取り違えない。
//! どの演算も Wasm の SIMD の一つか数個の命令で書ける。128 ビットの値を持たない CPU の演算の型は、値の無い [`NoVector`]。

use alloc::string::String;
use core::convert::Infallible;
use core::fmt::Debug;
use core::hash::Hash;


use super::Value;

mod float;
mod fused;
mod ops;
pub use self::float::{Change, FloatBin, FloatUn, NAN32, NAN64, Order, Toward, from_word, lane_of, to_word};
pub use self::ops::{Half, Middle, Short, Sign, Tiny, VectorBin, VectorUn};

mod packed;
pub use self::packed::{Packed};

/// 値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 一語。
    Word,
    /// 128 ビット。
    Vector,
}

/// 128 ビットの値の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct V128(pub Value);

impl V128 {
    /// 番号を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: `map` が返した番号の 128 ビットの値 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub fn map(self, map: impl FnOnce(Value) -> Value) -> V128 {
        V128(map(self.0))
    }
}

/// 値の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Datum<W> {
    /// 一語。
    Word(W),
    /// 128 ビット。
    Vector(u128),
}

/// 簡約の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folded<V> {
    /// 既にある値。
    Same(Value),
    /// 一語の定数。
    Word(u64),
    /// 演算。
    New(V),
}

/// CPU の種類ごとの、128 ビットの値の演算の型。
pub trait Lanes: Copy + Debug + Eq + Hash {
    /// 128 ビットの値がありうるか。無ければ、種類の検査をしない。
    const ANY: bool;
    /// 使う値。
    ///
    /// # 契約
    /// - 後: 使う値を決まった順に、前へ詰めて並べたもの @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn operands(self) -> [Option<Value>; 3];
    /// 使う値の `at` 番目の種類。
    ///
    /// # 契約
    /// - 後: [`Lanes::operands`] の `at` 番目の種類 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn operand(self, at: usize) -> Kind;
    /// 作る値の種類。
    ///
    /// # 契約
    /// - 後: 作る値の種類 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn kind(self) -> Kind;
    /// 既にある 128 ビットの値と同じ値。
    ///
    /// # 契約
    /// - 拒む: 128 ビットの値を持たない CPU なら `None`
    /// - 後: `value` と同じ 128 ビットの値を作る演算 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn same(value: Value) -> Option<Self>;
    /// 使う値を `map` で置き換えた演算。
    ///
    /// # 契約
    /// - 後: 使う値を `map` で置き換えた演算 @test(simplify_is_equivalent_on_x64_blocks)
    #[must_use]
    fn map(self, map: impl FnMut(Value) -> Value) -> Self;
    /// 値。`get` は使う値の中身を返す。
    ///
    /// # 契約
    /// - 拒む: `get` が `None` を返すか、種類が違えば `None`
    /// - 後: 演算の値 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn apply<G: Fn(Value) -> Option<Datum<u64>>>(self, get: G) -> Option<Datum<u64>>;
    /// 同じ値になる、より簡単な形。`packed` は 128 ビットの演算の定義、`word` は一語の定数。
    ///
    /// # 契約
    /// - 後: 同じ値になる形 @test(simplify_is_equivalent_on_x64_blocks) @test(vector_folds_keep_the_value)
    fn fold<P: Fn(Value) -> Option<Self>, W: Fn(Value) -> Option<u64>>(self, packed: P, word: W) -> Folded<Self>;
    /// SMT-LIB2 の式 (一語は 64 ビット)。使う値の名前は `name` が返す。
    ///
    /// # 契約
    /// - 後: [`Lanes::apply`] と同じ値の式 @test(vector_formulas_mean_what_the_lane_functions_compute)
    fn formula(self, name: impl Fn(Value) -> String) -> String;
}

/// 128 ビットの値を持たない CPU の演算 (値が無い)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoVector(pub Infallible);

impl Lanes for NoVector {
    const ANY: bool = false;

    fn operands(self) -> [Option<Value>; 3] {
        match self.0 {}
    }

    fn operand(self, _at: usize) -> Kind {
        match self.0 {}
    }

    fn kind(self) -> Kind {
        match self.0 {}
    }

    fn same(_value: Value) -> Option<NoVector> {
        None
    }

    fn map(self, _map: impl FnMut(Value) -> Value) -> NoVector {
        match self.0 {}
    }

    fn apply<G: Fn(Value) -> Option<Datum<u64>>>(self, _get: G) -> Option<Datum<u64>> {
        match self.0 {}
    }

    fn fold<P: Fn(Value) -> Option<NoVector>, W: Fn(Value) -> Option<u64>>(self, _packed: P, _word: W) -> Folded<NoVector> {
        match self.0 {}
    }

    fn formula(self, _name: impl Fn(Value) -> String) -> String {
        match self.0 {}
    }
}
