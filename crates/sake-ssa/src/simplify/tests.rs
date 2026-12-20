//! 共有表の衝突と、成長で欄の位置が変わる境界の検査。

use alloc::vec::Vec;

use super::{Node, Seen, Table, Value};
use sake_cpu::integer::saturating_u32_from_usize;

/// 同じ欄から始まる値が表の末尾を跨いで衝突し、表が二度成長しても、既存の値を見失わない。
#[test]
fn collisions_keep_their_values_when_the_table_grows() {
    let nodes: Vec<Node> = (0..65_536u32).map(Node::Const).filter(|node| Seen::start(*node, 63) == 63).take(96).collect();
    assert_eq!(nodes.len(), 96);
    let mut table = Table { nodes: Vec::new(), seen: Seen::with_room(0) };
    // 一巡目に全て挿入し、二巡目は同じ値を引く。どちらも値の番号は初めの挿入順に一致する。
    for _ in 0..2 {
        for (at, node) in nodes.iter().copied().enumerate() {
            assert_eq!(table.add(node), Value(saturating_u32_from_usize(at)));
        }
        assert!(table.seen.slots.len() >= 256);
        assert_eq!(table.nodes.len(), nodes.len());
    }
}

proptest::proptest! {
    /// 無作為な値の列 (重複を含む) を、無作為な初めの大きさの表に足す。同じ値は初めに足した番号を
    /// 返し、違う値は新しい番号になる。空き欄を使い回す挿入が、成長を跨いでも値を取り違えない。
    #[test]
    fn the_table_returns_the_first_number_of_each_value(values in proptest::collection::vec(0u32..64, 0..300), room in 0usize..8) {
        let mut table = Table { nodes: Vec::new(), seen: Seen::with_room(room) };
        let mut first: Vec<(u32, Value)> = Vec::new();
        for value in values {
            let got = table.add(Node::Const(value));
            match first.iter().find(|(seen, _)| *seen == value) {
                Some((_, number)) => proptest::prop_assert_eq!(got, *number),
                None => {
                    proptest::prop_assert_eq!(got, Value(saturating_u32_from_usize(first.len())));
                    first.push((value, got));
                }
            }
        }
        proptest::prop_assert_eq!(table.nodes.len(), first.len());
    }
}
