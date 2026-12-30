//! Clear の範囲の証明。

use sake_raster::geom::Rect;

use super::clipped;

/// Clear の矩形は、両方に入る点だけを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_clear_rects() {
    let rect : Rect<i32> = kani::any();
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    let (x, y): (u32, u32) = (kani::any(), kani::any());
    let within = |left: i64, top: i64, right: i64, bottom: i64| i64::from(x) >= left && i64::from(x) < right && i64::from(y) >= top && i64::from(y) < bottom;
    let both = within(i64::from(rect.left), i64::from(rect.top), i64::from(rect.right), i64::from(rect.bottom)) && x < width && y < height;
    match clipped(rect, Rect { left: 0, top: 0, right: width, bottom: height }) {
        Some(part) => {
            assert!(part.left < part.right && part.top < part.bottom);
            assert_eq!(within(i64::from(part.left), i64::from(part.top), i64::from(part.right), i64::from(part.bottom)), both);
        }
        None => assert!(!both),
    }
}
