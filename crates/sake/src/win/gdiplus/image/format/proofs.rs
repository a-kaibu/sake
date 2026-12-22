//! 色の並びの番号の、全ての値についての性質。

use super::PixelFormat;

/// 番号と並びは一対一で、ビット数とパレットの印は番号に入っている。
#[kani::proof]
#[kani::unwind(17)]
fn gdiplus_pixel_formats() {
    let format: PixelFormat = kani::any();
    let (code, bits) = (format.code(), format.bits());
    assert!(PixelFormat::of(code) == Some(format));
    assert!((bits == 0) == (format == PixelFormat::Undefined));
    assert!(bits <= 64 && (matches!(bits, 0 | 1 | 4) || bits % 8 == 0));
    assert!(format.indexed() == (code & 0x0001_0000 != 0));
    let other: u32 = kani::any();
    assert!(PixelFormat::of(other).is_none_or(|format| format.code() == other));
}
