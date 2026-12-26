//! 画素の番地と大きさの、全ての値についての性質。

use super::{Plane, packed_size};
use crate::pixel::format::PixelFormat;
use sake_geom::{Point, Size};

/// 番地と前の画素の数は画素の始めのビットを表し、並びの長さは画素の入る最小のバイト数。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_pixel_places() {
    let (format, x): (PixelFormat, u32) = (kani::any(), kani::any());
    kani::assume(format.has_size() && x < 1 << 25);
    let bits = format.bits();
    let plane = Plane { format, width: 0, height: 0, stride: kani::any(), scan0: 0 };
    let (at, before) = plane.byte_of(Point { x, y: 0 });
    assert!(at * 8 + before * bits == x * bits && (bits < 8 || before == 0) && before < 8);
    let (span, whole) = (plane.span(x) as u64 * 8, u64::from(x) * u64::from(bits));
    assert!(span >= whole && span < whole + 8);
    match packed_size(format, Size { width: x, height: 3 }) {
        Some((stride, size)) => assert!(stride % 4 == 0 && u64::from(stride) * 8 >= whole && u64::from(stride) * 8 < whole + 32 && size == stride * 3),
        None => assert!(whole + 31 > 0x7fff_ffff || (whole + 31) / 32 * 12 > 0x7fff_ffff),
    }
}
