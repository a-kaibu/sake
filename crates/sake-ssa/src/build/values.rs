//! 値を作る小さい操作: 定数、二項の演算、ビットの取り出しと差し込み。

use crate::ir::{Bin, Node, Value};
use crate::isa::{Isa, Word};
use super::{Breadth, Builder, position};

impl<M: Isa> Builder<M> {
    /// 定数 `value` の値。
    #[flux_rs::spec(fn(&mut Self, _) -> Value)]
    pub(crate) fn c(&mut self, value: M::Word) -> Value {
        self.intern(Node::Const(value))
    }

    /// `a op b` の値。同じ式は既にある値を使う (交換できる演算は番号の順に寄せる)。
    pub(crate) fn bin(&mut self, op: Bin, a: Value, b: Value) -> Value {
        let (a, b) = if op.commutes() && b < a { (b, a) } else { (a, b) };
        self.intern(Node::Bin(op, a, b))
    }

    /// 32 ビットの定数 (上は 0) との演算。
    #[flux_rs::spec(fn(&mut Self, Bin, Value, u32) -> Value)]
    pub(crate) fn bin_n(&mut self, op: Bin, a: Value, b: u32) -> Value {
        self.bin_c(op, a, M::Word::from(b))
    }

    /// 定数との演算。
    #[flux_rs::spec(fn(&mut Self, Bin, Value, _) -> Value)]
    pub(crate) fn bin_c(&mut self, op: Bin, a: Value, b: M::Word) -> Value {
        let b = self.c(b);
        self.bin(op, a, b)
    }

    /// `condition` が 0 でなければ `then`、0 なら `otherwise` の値。
    pub(crate) fn select(&mut self, condition: Value, then: Value, otherwise: Value) -> Value {
        self.intern(Node::Select(condition, then, otherwise))
    }

    /// 0 か 1 の値の否定。
    pub(crate) fn not1(&mut self, a: Value) -> Value {
        self.bin_n(Bin::Xor, a, 1)
    }

    /// ビット `at` (0 か 1)。
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    pub(crate) fn bit(&mut self, a: Value, at: u32) -> Value {
        let shifted = self.bin_n(Bin::Shr, a, at);
        self.bin_n(Bin::And, shifted, 1)
    }

    /// EFLAGS のビット `flag` (0 か 1)。
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    pub(crate) fn flag(&mut self, flags: Value, flag: u32) -> Value {
        self.bit(flags, position(flag))
    }

    /// 幅の最上位ビット (0 か 1)。
    pub(crate) fn msb(&mut self, width: impl Breadth, a: Value) -> Value {
        self.bit(a, width.bits().saturating_sub(1))
    }

    /// 幅 `width` の値を 32 ビットへ符号拡張する。
    pub(crate) fn sign_extend(&mut self, width: impl Breadth, a: Value) -> Value {
        let by = M::Word::BITS.saturating_sub(width.bits());
        let up = self.bin_n(Bin::Shl, a, by);
        self.bin_n(Bin::Sar, up, by)
    }

    /// `(old & !mask) | (value & mask)`。
    #[flux_rs::spec(fn(&mut Self, Value, _, Value) -> Value)]
    pub(crate) fn with(&mut self, old: Value, mask: M::Word, value: Value) -> Value {
        let kept = self.bin_c(Bin::And, old, !mask);
        let new = self.bin_c(Bin::And, value, mask);
        self.bin(Bin::Or, kept, new)
    }

    /// `(a >> at) & mask` の値。
    #[flux_rs::spec(fn(&mut Self, Value, u32, _) -> Value)]
    pub(super) fn bit_field(&mut self, a: Value, at: u32, mask: M::Word) -> Value {
        let shifted = self.bin_n(Bin::Shr, a, at);
        self.bin_c(Bin::And, shifted, mask)
    }
}
