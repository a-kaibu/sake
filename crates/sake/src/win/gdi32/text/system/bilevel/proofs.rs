//! 平滑化しない字の幅の、画素の境の証明。

use super::edges;

/// 32 ビットの任意の端で、画素の境が端から半画素より離れず、半分のときは外の側になり、断らないこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_glyph_edges() {
    let (least, most): (i32, i32) = (kani::any(), kani::any());
    let (least, most) = (i64::from(least), i64::from(most));
    let found = edges(least, most);
    assert!(found.is_some());
    if let Some((left, right)) = found {
        let (before, after) = (least - i64::from(left) * 64, i64::from(right) * 64 - most);
        assert!(-32 < before && before <= 32);
        assert!(-32 < after && after <= 32);
    }
}
