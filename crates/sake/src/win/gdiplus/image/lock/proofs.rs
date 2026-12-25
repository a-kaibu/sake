//! 長方形が画素に収まるかの、全ての値についての性質。

use super::inside;
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::sheet::Plane;

/// 受け取るのは、空でなく、64 ビットで数えても画素の中に収まる長方形だけで、値は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_texture_parts() {
    let plane = Plane { format: PixelFormat::Argb32, width: kani::any(), height: kani::any(), stride: kani::any(), scan0: kani::any() };
    let words: [u32; 4] = kani::any();
    let [x, y, width, height] = words;
    let fits = |start: u32, length: u32, most: u32| length != 0 && u64::from(start) + u64::from(length) <= u64::from(most);
    match inside(&plane, words) {
        Some((loan, wide)) => assert!(fits(x, width, plane.width) && fits(y, height, plane.height) && (loan.x, loan.y, loan.height, wide) == (x, y, height, width)),
        None => assert!(!fits(x, width, plane.width) || !fits(y, height, plane.height)),
    }
}
