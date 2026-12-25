//! 画素の境の、全ての値についての性質。

use super::raised;

/// 切り上げた画素は、位置以上の最小の境。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_pixel_edges() {
    let at: i32 = kani::any();
    let edge = i64::from(raised(at)) * 16;
    assert!(edge >= i64::from(at) && edge - i64::from(at) < 16);
}
