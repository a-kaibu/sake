//! 領域の矩形と塗り方の証明。

use sake_raster::geom::Point;
use sake_geom::FillRule;

/// GDI.RGN.RECT。端点の小さい方だけを含むという仕様を、方向別に書く。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_rect_membership() {
    let [l, t, r, b, x, y]: [i32; 6] = kani::any();
    let rect = super::ordered_box([l, t, r, b]);
    let horizontal = (l <= x && x < r) || (r <= x && x < l);
    let vertical = (t <= y && y < b) || (b <= y && y < t);
    assert_eq!(rect.contains(Point { x: i64::from(x), y: i64::from(y) }), horizontal && vertical);
    assert_eq!(rect.is_empty(), l == r || t == b);
}

/// CreatePolygonRgn と CreatePolyPolygonRgn の塗り方: ALTERNATE (1) と WINDING (2) だけを受け、WINDING だけが向きの和。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_polygon_fill_modes() {
    let mode: u32 = kani::any();
    let rule = super::fill_rule(mode);
    assert_eq!(rule.is_some(), mode == 1 || mode == 2);
    assert_eq!(rule == Some(FillRule::Winding), mode == 2);
}
