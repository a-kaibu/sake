//! 値の式の計算。

use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Bin, Node, NodeOf, Un, Value, Wide};
use sake_ssa::isa::Word;
use wasm_encoder::Instruction;
use crate::wide::{Far, Target};
use super::{COMPUTE, Writer};

impl<M: Target> Writer<'_, M> {
    /// 値 `value` (一語なら i64、128 ビットなら v128) をスタックに積む: 局所変数に置く値はその局所変数を読み、式のまま書く値はその式を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` が式のまま書く値でなければ計算してある @caller
    /// - 後: 値 `value` を積む命令を足す
    pub(in crate::wide) fn value(&mut self, value: Value) {
        if self.inline.get(value.index()).copied().absent(Absent::PastEnd, false)
            && let Some(node) = self.block.node(value)
        {
            self.expression(node, value);
        } else {
            let local = self.local(value);
            self.op(Instruction::LocalGet(local));
        }
    }

    /// 値 `value` が 0 でないかの i32 をスタックに積む。使う所で書く比較は、広げずにそのまま使う。
    ///
    /// # 契約
    /// - 前: 値 `value` が式のまま書く値でなければ計算してある @caller
    /// - 後: 値が 0 でなければ 0 でない i32 を積む命令を足す
    pub(in crate::wide) fn truth(&mut self, value: Value) {
        if self.inline.get(value.index()).copied().absent(Absent::PastEnd, false)
            && let Some(Node::Bin(op, a, b)) = self.block.node(value)
        {
            if op == Bin::Xor && self.inverted_comparison(a, b) {
                return;
            }
            if matches!(op, Bin::Eq | Bin::Ult | Bin::Slt) && let Some(instruction) = crate::ops::wide_bin(op) {
                self.binary(op, a, b, instruction);
                return;
            }
        }
        self.value(value);
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
    }

    /// 値 `value` の定義 `node` の式をスタックに積む (使う値は計算してある)。
    ///
    /// # 契約
    /// - 前: `node` が使う値は計算してある @caller
    /// - 後: 値を積む命令を足す (読み出しの値は作用が書いた局所変数)
    pub(super) fn expression(&mut self, node: NodeOf<M>, value: Value) {
        match node {
            Node::Const(k) => self.op(Instruction::I64Const(k.long().cast_signed())),
            Node::Input(_) | Node::Load(_) => {
                let local = self.local(value);
                self.op(Instruction::LocalGet(local));
            }
            Node::Bin(op, a, b) => match crate::ops::wide_bin(op) {
                Some(instruction) => {
                    self.binary(op, a, b, instruction);
                    if matches!(op, Bin::Eq | Bin::Ult | Bin::Slt) {
                        self.op(Instruction::I64ExtendI32U);
                    }
                }
                None => self.far(if op == Bin::MulHigh { Far::MulHigh } else { Far::MulHighU }, a, b, None),
            },
            Node::Un(op, a) => {
                self.value(a);
                self.op(match op {
                    Un::Ctz => Instruction::I64Ctz,
                    Un::Clz => Instruction::I64Clz,
                });
            }
            Node::Select(c, a, b) => {
                self.value(a);
                self.value(b);
                self.truth(c);
                self.op(Instruction::Select);
            }
            Node::Wide(op, hi, lo, divisor) => self.wide(op, hi, lo, divisor),
            Node::Packed(op) => self.packed(M::packed(op)),
        }
    }

    /// 二つの一語の演算。0 との等値比較は i64.eqz、二つのシフトの形によって符号拡張や回転を一命令で書く。
    pub(super) fn binary(&mut self, op: Bin, a: Value, b: Value, instruction: Instruction<'static>) {
        if op == Bin::Eq && let Some(value) = crate::plan::equal_zero(self.block, a, b) {
            self.value(value);
            self.op(Instruction::I64Eqz);
        } else if op == Bin::Sar && let Some((source, extension)) = self.sign_extension(a, b) {
            self.value(source);
            self.op(extension);
        } else if op == Bin::Or && let Some((source, count, rotation)) = self.rotation(a, b) {
            self.value(source);
            self.value(count);
            self.op(rotation);
        } else if op == Bin::Xor && self.inverted_comparison(a, b) {
            self.op(Instruction::I64ExtendI32U);
        } else {
            self.value(a);
            self.value(b);
            self.op(instruction);
        }
    }

    /// `(x << n) >>s n` は、両方が同じ定数で、左シフトが式のまま書かれるときだけ符号拡張にする。
    fn sign_extension(&self, a: Value, b: Value) -> Option<(Value, Instruction<'static>)> {
        if self.inline.get(a.index()) != Some(&true) {
            return None;
        }
        let Node::Bin(Bin::Shl, source, by) = self.block.node(a)? else { return None };
        let shift = self.block.constant(by)?.long();
        if self.block.constant(b)?.long() != shift {
            return None;
        }
        let instruction = match shift {
            56 => Instruction::I64Extend8S,
            48 => Instruction::I64Extend16S,
            32 => Instruction::I64Extend32S,
            _ => return None,
        };
        Some((source, instruction))
    }

    /// 同じ値を左右にずらし、二つの回数の和が 64 の倍数なら一語の回転になる。
    /// シフトの値が他でも使われるときは局所変数をそのまま使う。
    fn rotation(&self, a: Value, b: Value) -> Option<(Value, Value, Instruction<'static>)> {
        let (left, right) = if matches!(self.block.node(a), Some(Node::Bin(Bin::Shl, ..))) { (a, b) } else { (b, a) };
        if self.inline.get(left.index()) != Some(&true) || self.inline.get(right.index()) != Some(&true) {
            return None;
        }
        let Node::Bin(Bin::Shl, source, up) = self.block.node(left)? else { return None };
        let Node::Bin(Bin::Shr, other, down) = self.block.node(right)? else { return None };
        if source != other {
            return None;
        }
        if self.complementary_count(down, up) {
            Some((source, up, Instruction::I64Rotl))
        } else if self.complementary_count(up, down) {
            Some((source, down, Instruction::I64Rotr))
        } else {
            None
        }
    }

    /// シフトの回数は 64 で割った余り。定数の二つか、式のまま書く「64 の倍数 - 回数」だけを認める。
    fn complementary_count(&self, rest: Value, count: Value) -> bool {
        if let (Some(a), Some(b)) = (self.block.constant(rest), self.block.constant(count)) {
            return a.long().wrapping_add(b.long()).is_multiple_of(64);
        }
        self.inline.get(rest.index()) == Some(&true)
            && matches!(self.block.node(rest), Some(Node::Bin(Bin::Sub, base, by))
                if by == count && self.block.constant(base).is_some_and(|base| base.long().is_multiple_of(64)))
    }

    /// 比較の結果は 0 か 1 なので、1 との XOR は反対の比較にできる。
    /// 比較が局所変数にあるときや、他の値との XOR は元の演算を保つ。
    fn inverted_comparison(&mut self, a: Value, b: Value) -> bool {
        let (comparison, one) = if self.is_const(a, 1) { (b, a) } else { (a, b) };
        if !self.is_const(one, 1) || self.inline.get(comparison.index()) != Some(&true) {
            return false;
        }
        let Some(Node::Bin(op, left, right)) = self.block.node(comparison) else { return false };
        let instruction = match op {
            Bin::Eq => Instruction::I64Ne,
            Bin::Ult => Instruction::I64GeU,
            Bin::Slt => Instruction::I64GeS,
            Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Mul | Bin::MulHigh | Bin::MulHighU => return false,
        };
        if op == Bin::Eq && let Some(value) = crate::plan::equal_zero(self.block, left, right) {
            self.value(value);
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
        } else {
            self.value(left);
            self.value(right);
            self.op(instruction);
        }
        true
    }

    /// `env.compute` で演算 `op` を計算する。
    ///
    /// # 契約
    /// - 前: 引数は計算してある @caller
    /// - 後: 演算の答えの i64 を積む命令を足す (`c` が無ければ 0)
    pub(super) fn far(&mut self, op: Far, a: Value, b: Value, c: Option<Value>) {
        self.op(Instruction::I32Const(op.code().cast_signed()));
        self.value(a);
        self.value(b);
        match c {
            Some(c) => self.value(c),
            None => self.op(Instruction::I64Const(0)),
        }
        self.op(Instruction::Call(COMPUTE));
    }

    /// 値 `value` が定数 `k` か。
    ///
    /// # 契約
    /// - 後: 値の定義が定数 `k` なら真
    #[flux_rs::spec(fn(&Self, Value, u32) -> bool)]
    pub(super) fn is_const(&self, value: Value, k: u32) -> bool {
        matches!(self.block.node(value), Some(Node::Const(c)) if c.long() == u64::from(k))
    }

    /// 二語 `hi:lo` を `divisor` で割る演算。上位が 0 の符号なしの割り算と、上位が下位の符号の広がりの符号つきの割り算は、Wasm の
    /// 一語の割り算で計算する (コンパイラの出す割り算はこの二つ)。
    ///
    /// # 契約
    /// - 前: 引数は計算してある @caller
    /// - 後: `op` の値の i64 を積む命令を足す
    pub(super) fn wide(&mut self, op: Wide, hi: Value, lo: Value, divisor: Value) {
        let one_word = match op {
            Wide::DivU | Wide::RemU | Wide::OverU => self.is_const(hi, 0),
            Wide::DivS | Wide::RemS | Wide::OverS => matches!(self.block.node(hi), Some(Node::Bin(Bin::Sar, of, by)) if of == lo && self.is_const(by, 63)),
        };
        if one_word {
            crate::divide::word(self, op, lo, divisor);
        } else {
            self.far(Far::Wide(op), hi, lo, Some(divisor));
        }
    }

    /// 値 `at` を局所変数へ計算する (使う値は計算してある)。入口の値・読み出しの値・式のまま書く値は何もしない。
    ///
    /// # 契約
    /// - 前: 値 `at` が使う値は計算してある @caller
    /// - 後: 値 `at` を局所変数へ計算する命令を足す
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub(super) fn compute(&mut self, at: usize) {
        let (Some(value), Some(node)) = (Value::at(at), self.block.node_at(at)) else { return };
        if matches!(node, Node::Load(_) | Node::Input(_)) || self.inline.get(at).copied().absent(Absent::PastEnd, false) {
            return;
        }
        self.expression(node, value);
        let local = self.local(value);
        self.op(Instruction::LocalSet(local));
    }
}
