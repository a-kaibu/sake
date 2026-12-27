//! このモジュールの試験。

use super::Order;

/// 番地順の番号を保ったまま継続先を末尾に置き、他の相対順を変えない。
#[test]
fn a_tail_layout_keeps_all_other_indices_in_order() {
    for count in 2..=crate::region::BLOCKS_MOST {
        for tail in 1..count {
            let order = Order { tail: Some(tail) };
            assert_eq!(order.emitted(0, count), 0);
            assert_eq!(order.emitted(tail, count), count.saturating_sub(1));
            for at in 0..count {
                assert_eq!(order.original(order.emitted(at, count), count), at);
            }
            let others: Vec<_> = (0..count).filter(|at| *at != tail).map(|at| order.emitted(at, count)).collect();
            assert_eq!(others, (0..count.saturating_sub(1)).collect::<Vec<_>>());
        }
    }
}
