//! 領域の分岐と select で、行き先を入れ替えて省ける否定。

use sake_ssa::ir::{Bin, Block, Node, Value, Wide};
use super::Tier;

impl Tier<'_> {
    /// select の行き先と条件を一緒に簡約する。JNZ の (x == 0) ^ 1 なら条件は x そのもの。
    pub(super) fn selected(&self, mut c: Value, mut a: Value, mut b: Value) -> (Value, Value, Value) {
        while let Some(other) = self.inverse(c) {
            core::mem::swap(&mut a, &mut b);
            c = other;
        }
        (c, a, b)
    }

    /// 使う所に式を書く条件だけを反転する。局所変数に置いた条件の式は計算し直さない。
    pub(super) fn inverse(&self, value: Value) -> Option<Value> {
        if self.inline.get(value.index()) == Some(&true) {
            inverse_operand(self.block, value)
        } else {
            None
        }
    }
}

/// (x == 0) の否定は x 自体の非零判定。比較の結果 (0 または 1) と 1 の XOR の否定は元の比較。
/// 任意の整数の XOR は反転とみなさない。
fn inverse_operand(block: &Block, value: Value) -> Option<Value> {
    match block.node(value)? {
        Node::Bin(Bin::Eq, a, b) => crate::plan::equal_zero(block, a, b),
        Node::Bin(Bin::Xor, a, b) => {
            let (other, one) = if block.node(a) == Some(Node::Const(1)) { (b, a) } else { (a, b) };
            if block.node(one) == Some(Node::Const(1))
                && matches!(block.node(other), Some(Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, ..) | Node::Wide(Wide::OverU | Wide::OverS, ..)))
            {
                Some(other)
            } else {
                None
            }
        }
        Node::Const(_) | Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => None,
    }
}

#[cfg(test)]
mod inverse_tests {
    use super::*;
    use sake_ssa::ir::Wide;
    use sake_ssa::ir::{Input, Stop};

    #[test]
    fn inversion_uses_only_zero_equality_or_explicit_boolean_complements() {
        let block = Block {
            start: 0,
            end: 0,
            nodes: vec![
                Node::Input(Input::Reg(sake_cpu::Reg::Eax)),
                Node::Const(0),
                Node::Const(1),
                Node::Bin(Bin::Eq, Value(0), Value(1)),
                Node::Bin(Bin::Eq, Value(1), Value(0)),
                Node::Bin(Bin::Xor, Value(3), Value(2)),
                Node::Bin(Bin::Xor, Value(2), Value(4)),
                Node::Bin(Bin::Xor, Value(0), Value(2)),
                Node::Bin(Bin::Eq, Value(0), Value(2)),
                Node::Bin(Bin::Ult, Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(9), Value(2)),
                Node::Bin(Bin::Slt, Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(11), Value(2)),
                Node::Wide(Wide::OverU, Value(0), Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(13), Value(2)),
                Node::Wide(Wide::OverS, Value(0), Value(0), Value(2)),
                Node::Bin(Bin::Xor, Value(15), Value(2)),
            ],
            effects: vec![],
            steps: vec![],
            stop: Stop::Limit,
        };
        for (node, expected) in [
            (3, Some(0)), (4, Some(0)), (5, Some(3)), (6, Some(4)),
            (7, None), (8, None), (10, Some(9)), (12, Some(11)),
            (14, Some(13)), (16, Some(15)), (17, None),
        ] {
            assert_eq!(inverse_operand(&block, Value(node)), expected.map(Value));
        }
    }
}
