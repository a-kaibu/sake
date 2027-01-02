//! DIB の見出しから、画素の並びを作る。

use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::plane::Plane;

/// DIB の画素の形と場所。
#[derive(Clone, Copy, Debug)]
pub struct Dib {
    /// 幅。
    pub width: u32,
    /// 高さ。正なら下から上へ並ぶ。
    pub height: i32,
    /// 1 画素のビット数。
    pub bits: u32,
    /// 画素の番地。
    pub at: u32,
}

/// `dib` の画素の並びと、番号の色の最大の数。
/// 大きさかビット数が測った形でなければ `None`。
///
/// # 契約
/// - 後: 行の幅は 4 の倍数で、下から上へ並ぶなら `scan0` は最後の行を指し、行の幅は負 @proptest(sake_gdiplus_core::image::dib::tests::a_dib_is_read_from_the_top)
#[must_use]
pub fn dib_plane(Dib { width, height, bits, at }: Dib) -> Option<(Plane, u32)> {
    let (format, colors) = match bits {
        1 => (PixelFormat::Index1, 2),
        4 => (PixelFormat::Index4, 16),
        8 => (PixelFormat::Index8, 256),
        16 => (PixelFormat::Rgb555, 0),
        24 => (PixelFormat::Rgb24, 0),
        32 => (PixelFormat::Rgb32, 0),
        _ => return None,
    };
    if width == 0 || height == 0 {
        return None;
    }
    let stride = width.checked_mul(bits)?.checked_add(31)? / 32;
    let stride = stride.checked_mul(4)?;
    let rows = height.unsigned_abs();
    stride.checked_mul(rows).filter(|bytes| *bytes <= i32::MAX.cast_unsigned())?;
    let (scan0, stride) = if height > 0 { (at.wrapping_add(stride.wrapping_mul(rows.wrapping_sub(1))), 0_u32.wrapping_sub(stride)) } else { (at, stride) };
    Some((Plane { format, width, height: rows, stride, scan0 }, colors))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_dib_is_read_from_the_top(width in 1_u32..100, height in -100_i32..100, bits in prop::sample::select(vec![1_u32, 4, 8, 16, 24, 32]), at in 0x1000_u32..0x10_0000) {
            let found = dib_plane(Dib { width, height, bits, at });
            prop_assert_eq!(found.is_none(), height == 0);
            let Some((plane, colors)) = found else { return Ok(()) };
            let stride = plane.stride.cast_signed();
            prop_assert_eq!(stride % 4, 0);
            prop_assert_eq!(stride < 0, height > 0);
            let last = plane.scan0.wrapping_add(plane.stride.wrapping_mul(plane.height.wrapping_sub(1)));
            prop_assert_eq!(if height > 0 { last } else { plane.scan0 }, at);
            prop_assert_eq!(colors > 0, bits <= 8);
        }
    }
}
