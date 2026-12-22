//! 辺と標本の行の交わる位置の性質。

use super::Edge;

/// 交わる標本は、辺の位置以上の最小の標本。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_edge_crossings() {
    let (left, top, right, bottom): (i8, i8, i8, i8) = (kani::any(), kani::any(), kani::any(), kani::any());
    let row: i8 = kani::any();
    let edge = Edge::between((left.into(), top.into()), (right.into(), bottom.into()));
    assert!(edge.top.1 <= edge.bottom.1);
    let place = i32::from(row) * 16;
    match edge.crossing(i32::from(row)) {
        None => assert!(place < edge.top.1 || edge.bottom.1 <= place),
        Some(at) => {
            let tall = edge.bottom.1 - edge.top.1;
            let reached = edge.top.0 * tall + (place - edge.top.1) * (edge.bottom.0 - edge.top.0);
            assert!(at * 16 * tall >= reached && (at - 1) * 16 * tall < reached);
        }
    }
}
