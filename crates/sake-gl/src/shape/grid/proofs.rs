//! 格子の座標の Kani の証明。

use super::Sub;

/// 画素の中心はその画素に含まれ、どの座標も、含まれる画素の両端の間にある。
#[kani::proof]
#[kani::unwind(1)]
fn gl_shape_cells() {
    let (pixel, value): (i32, i64) = kani::any();
    assert!(Sub::center(i64::from(pixel)).pixel() == i64::from(pixel));
    let low = Sub(value).pixel();
    assert!(low.checked_mul(256).is_some_and(|edge| edge <= value && value - edge < 256));
}
