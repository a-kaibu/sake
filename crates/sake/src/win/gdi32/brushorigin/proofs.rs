//! ブラシの原点の証明。

use super::BrushOrigin;

/// 作ったときからの任意の二つの操作の後の任意の原点で、置く・選び替える・戻すの答えと並べる原点が測った規則どおりになる。
#[kani::proof]
#[kani::unwind(9)]
#[kani::solver(cadical)]
fn gdi_brush_origin() {
    let (first, second): ([i32; 2], [i32; 2]) = (kani::any(), kani::any());
    let mut origin = BrushOrigin::INITIAL.placed(first);
    assert!(origin.told() == first && origin.used() == first);
    if kani::any() {
        origin = origin.reselected();
        assert!(origin.told() == first && origin.used() == [0, 0]);
    }
    let placed = origin.placed(second);
    assert!(placed.told() == second);
    assert!(placed.used() == if second == first { origin.used() } else { second });
    let restored = origin.restored();
    assert!(restored.told() == first && restored.used() == first);
}
