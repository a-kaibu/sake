//! 枠の分け方の Kani の検証。

use sake_raster::gdi::region::Area;

use super::edges;

/// 枠の四つの辺は、幅と高さが 2 以上の矩形で、枠の点をちょうど一度ずつ持つ。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_look_edges_do_not_overlap() {
    let (left, top, width, height): (i32, i32, i32, i32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    kani::assume(width >= 2 && height >= 2);
    let (left, top, x, y) = (i64::from(left), i64::from(top), i64::from(x), i64::from(y));
    let (right, bottom) = (left + i64::from(width), top + i64::from(height));
    let edges = edges(Area { left, top, right, bottom });
    let mut holding = 0;
    for edge in edges {
        if x >= edge.left && x < edge.right && y >= edge.top && y < edge.bottom {
            holding += 1;
        }
    }
    let inside = x >= left && x < right && y >= top && y < bottom;
    let border = inside && (x == left || x == right - 1 || y == top || y == bottom - 1);
    assert_eq!(holding, u32::from(border));
}
