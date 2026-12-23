//! 共有表の衝突と、成長で欄の位置が変わる境界の検査。

use alloc::vec::Vec;

use crate::ir::{Input, NoVector};

use super::{Node, Seen, Table, Value};

fn empty_table(room: usize) -> Table<u32, Input, NoVector> {
    Table { nodes: Vec::new(), reached: Vec::new(), seen: Seen::with_room(room), zero: None, one: None, full: false }
}

fn table_with_input() -> (Table<u32, Input, NoVector>, Value) {
    let mut table = empty_table(0);
    let input = table.add(Node::Input(Input::Reg(sake_cpu::Reg::Eax)));
    (table, input)
}

/// 同じ欄から始まる値が表の末尾を跨いで衝突し、表が二度成長しても、既存の値を見失わない。
#[test]
fn collisions_keep_their_values_when_the_table_grows() {
    let nodes: Vec<Node> = (0..65_536u32).map(Node::Const).filter(|node| Seen::start(*node, 63) == 63).take(96).collect();
    assert_eq!(nodes.len(), 96);
    let mut table = empty_table(0);
    // 一巡目に全て挿入し、二巡目は同じ値を引く。どちらも値の番号は初めの挿入順に一致する。
    for _ in 0..2 {
        for (at, node) in nodes.iter().copied().enumerate() {
            assert_eq!(table.add(node), Value::at(at).unwrap());
        }
        assert!(table.seen.slots.len() >= 256);
        assert_eq!(table.nodes.len(), nodes.len());
    }
}

/// The frequently used constants keep their first number even while the
/// general table grows, without occupying its hash slots.
#[test]
fn small_constants_keep_their_numbers_across_growth() {
    let mut table = empty_table(0);
    let zero = table.add(Node::Const(0));
    let one = table.add(Node::Const(1));
    for k in 2..=256 {
        table.add(Node::Const(k));
    }
    assert_eq!(table.add(Node::Const(0)), zero);
    assert_eq!(table.add(Node::Const(1)), one);
    assert_eq!(table.reach(zero), 0);
    assert_eq!(table.reach(one), 1);
    assert_eq!(table.nodes.len(), 257);
    assert_eq!(table.seen.len, 255);
}

proptest::proptest! {
    /// 無作為な値の列 (重複を含む) を、無作為な初めの大きさの表に足す。同じ値は初めに足した番号を
    /// 返し、違う値は新しい番号になる。空き欄を使い回す挿入が、成長を跨いでも値を取り違えない。
    #[test]
    fn the_table_returns_the_first_number_of_each_value(values in proptest::collection::vec(0u32..64, 0..300), room in 0usize..8) {
        let mut table = empty_table(room);
        let mut first: Vec<(u32, Value)> = Vec::new();
        for value in values {
            let got = table.add(Node::Const(value));
            if let Some((_, number)) = first.iter().find(|(seen, _)| *seen == value) { proptest::prop_assert_eq!(got, *number) } else {
                proptest::prop_assert_eq!(got, Value::at(first.len()).unwrap());
                first.push((value, got));
            }
        }
        proptest::prop_assert_eq!(table.nodes.len(), first.len());
    }
}

/// 節を足したときの事実を従来の再帰的な走査と比べる。未知の事実と繰り返す参照も成長を跨いで保つ。
#[test]
fn cached_reach_matches_recursive_walk() {
    use crate::ir::{Bin, Un, Wide};
    fn reference(table: &Table<u32, Input, NoVector>, a: Value) -> Option<u32> {
        match table.node(a)? {
            Node::Const(k) => Some(k),
            Node::Bin(Bin::And, x, y) => table.constant(x).or_else(|| table.constant(y)),
            Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, _, _) | Node::Wide(Wide::OverU | Wide::OverS, ..) => Some(1),
            Node::Un(..) => Some(63),
            Node::Bin(Bin::Or | Bin::Xor, x, y) | Node::Select(_, x, y) => Some(reference(table, x)? | reference(table, y)?),
            Node::Bin(Bin::Shl, x, by) => Some(reference(table, x).unwrap_or(u32::MAX).wrapping_shl(table.constant(by)?)),
            Node::Bin(Bin::Shr, x, by) => Some(reference(table, x).unwrap_or(u32::MAX).wrapping_shr(table.constant(by)?)),
            Node::Input(_) | Node::Load(_) | Node::Bin(Bin::Add | Bin::Sub | Bin::Sar | Bin::Mul | Bin::MulHigh | Bin::MulHighU, _, _) | Node::Wide(Wide::DivU | Wide::RemU | Wide::DivS | Wide::RemS, ..) | Node::Packed(_) => None,
        }
    }
    let (mut table, input) = table_with_input();
    let mut values = alloc::vec![input, table.add(Node::Const(0xff)), table.add(Node::Const(8)), table.add(Node::Const(0))];
    for i in 0..160usize {
        let a = values[i % values.len()];
        let b = values[i.wrapping_mul(7).wrapping_add(1) % values.len()];
        let node = match i % 9 {
            0 => Node::Const(u32::try_from(i).unwrap()),
            1 => Node::Bin(Bin::And, a, b),
            2 => Node::Bin(Bin::Or, a, b),
            3 => Node::Bin(Bin::Xor, a, b),
            4 => Node::Bin(Bin::Shl, a, b),
            5 => Node::Bin(Bin::Shr, a, b),
            6 => Node::Select(input, a, b),
            7 => Node::Un(Un::Clz, a),
            _ => Node::Bin(Bin::Eq, a, b),
        };
        let value = table.add(node);
        values.push(value);
        assert_eq!(table.reach(value), reference(&table, value).unwrap_or(u32::MAX));
    }
    for value in values {
        assert_eq!(table.reach(value), reference(&table, value).unwrap_or(u32::MAX));
    }
    assert_eq!(table.reached.len(), table.nodes.len());
}

/// 同じ部分式を繰り返す深い共有グラフでも、先に求めた事実を使う。
#[test]
fn shared_reach_stays_bounded() {
    use crate::ir::Bin;
    let (mut table, input) = table_with_input();
    let mask = table.add(Node::Const(0xff));
    let mut value = table.add(Node::Bin(Bin::And, input, mask));
    for _ in 0..128 {
        let left = table.add(Node::Bin(Bin::Or, value, value));
        value = table.add(Node::Bin(Bin::Xor, left, value));
    }
    assert_eq!(table.reach(value), 0xff);
}
