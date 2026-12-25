//! 行の中の画素の、全ての値についての性質。

use super::{pixel, set_pixel};
use crate::win::gdiplus::image::format::PixelFormat;

/// 書いた画素だけが、書いた値の下のビットに変わる。
#[kani::proof]
#[kani::unwind(9)]
fn gdiplus_pixels_stay_apart() {
    let (format, value): (PixelFormat, u64) = (kani::any(), kani::any());
    let (index, other): (u32, u32) = (kani::any(), kani::any());
    kani::assume(index != other);
    let mut row: [u8; 16] = kani::any();
    let before = pixel(format, &row, other);
    let mask = if format.bits() == 64 { u64::MAX } else { (1u64 << format.bits()) - 1 };
    match set_pixel(format, &mut row, index, value) {
        Some(()) => assert!(pixel(format, &row, index) == Some(value & mask)),
        None => assert!(pixel(format, &row, index).is_none()),
    }
    assert!(pixel(format, &row, other) == before);
}
