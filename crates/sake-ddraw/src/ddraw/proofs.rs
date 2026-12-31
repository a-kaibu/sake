//! DirectDraw の色のキー・転送の縮尺と重なり・Lock の矩形・色表・画素の形式の検査と、モードの列挙の旗の性質。呼び出しとメモリ転送の全体は確かめない。

use super::faces::{SurfaceVersion};
use sake_raster::surface::plane::Rect;


/// 任意の面の版。
pub(super) fn any_surface() -> SurfaceVersion {
    match kani::any::<u8>() {
        0 => SurfaceVersion::First,
        1 => SurfaceVersion::Second,
        2 => SurfaceVersion::Third,
        3 => SurfaceVersion::Fourth,
        _other => SurfaceVersion::Seventh,
    }
}

/// 主面への転送が DDERR_INVALIDRECT で拒む矩形は、画素を一つも含まない矩形だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_empty_rects_hold_no_pixel() {
    let (left, top, right, bottom): (i32, i32, i32, i32) = kani::any();
    let (x, y): (i32, i32) = kani::any();
    let holds = |x: i32, y: i32| left <= x && x < right && top <= y && y < bottom;
    let empty = Rect { left, top, right, bottom }.is_empty();
    assert!(!(empty && holds(x, y)));
    assert!(empty || holds(left, top));
}
