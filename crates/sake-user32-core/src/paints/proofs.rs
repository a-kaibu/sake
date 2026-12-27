//! 更新の領域の座標の証明。

use sake_geom::{Point, Rect};

use super::local;

/// 画面の点が長方形の中にあるのは、原点を引いた点が範囲の中にあるとき。任意の長方形・原点・点。
#[kani::proof]
#[kani::unwind(1)]
fn user_uncover_local() {
    let rect = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let origin = Point { x: kani::any(), y: kani::any() };
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let area = local(rect, origin);
    let (across, down) = (i64::from(x) - i64::from(origin.x), i64::from(y) - i64::from(origin.y));
    let inside = area.left <= across && across < area.right && area.top <= down && down < area.bottom;
    assert_eq!(inside, rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom);
}
