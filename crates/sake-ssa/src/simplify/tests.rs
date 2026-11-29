//! 共有表の衝突と、成長で欄の位置が変わる境界の検査。

use alloc::vec::Vec;

use super::{Node, Seen, Table, Value};

/// 同じ欄から始まる値が表の末尾を跨いで衝突し、表が二度成長しても、既存の値を見失わない。
#[test]
fn collisions_keep_their_values_when_the_table_grows() {
    let nodes: Vec<Node> = (0..65_536u32).map(Node::Const).filter(|node| Seen::start(*node, 63) == 63).take(96).collect();
    assert_eq!(nodes.len(), 96);
    let mut table = Table { nodes: Vec::new(), seen: Seen::with_room(0) };
    // 一巡目に全て挿入し、二巡目は同じ値を引く。どちらも値の番号は初めの挿入順に一致する。
    for _ in 0..2 {
        for (at, node) in nodes.iter().copied().enumerate() {
            assert_eq!(table.add(node), Value(u32::try_from(at).unwrap_or(u32::MAX)));
        }
        assert!(table.seen.slots.len() >= 256);
        assert_eq!(table.nodes.len(), nodes.len());
    }
}
