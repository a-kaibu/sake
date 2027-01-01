//! このモジュールの試験。

use sake_ssa::demand::{FlagsWrite, flags_write};
use sake_ssa::ir::Value;
use sake_ssa::x64::X64;

use super::{Order, Through, Way, flags_through};

fn through(need: u32, full: bool, live: u32) -> Through {
    Through { need, full, live }
}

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

/// 自分へ分岐して、フラグを書くブロックは、自分の要るビットを次のブロックの要るビットとして数え、最後のフラグの値を作る。
#[test]
fn a_block_that_branches_to_itself_needs_its_own_flags() {
    let writer = (0..1000u64)
        .map(crate::wide::state_cases::lifted::<X64>)
        .find(|block| block.steps.last().is_some_and(|step| flags_write(block, step) != FlagsWrite::Unchanged))
        .unwrap();
    let other = crate::wide::state_cases::lifted::<X64>(0);
    let start = writer.start();
    let blocks = [other, writer];
    let after = |way| {
        let ways = [Way::Anywhere(Value::at(0).unwrap()), way];
        flags_through(&blocks, &ways, 1, |block, _| u32::from(core::ptr::eq(block, &raw const blocks[1])), |_| None)
    };
    assert_eq!(after(Way::To(start)), [through(0, false, 0), through(1, true, 1)]);
    assert_eq!(after(Way::To(start.wrapping_add(1))), [through(0, false, 0), through(1, false, 0)]);
}
