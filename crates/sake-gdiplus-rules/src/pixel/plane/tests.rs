use super::{Corner, Given, Plane, Skipped, given, packed_size, palette_bytes, whole_bytes};
use std::num::NonZeroU32;
use crate::pixel::format::PixelFormat;
use proptest::prelude::*;
use sake_geom::{Point, Size};

fn format() -> impl Strategy<Value = PixelFormat> {
    prop::sample::select(vec![PixelFormat::Index1, PixelFormat::Index4, PixelFormat::Index8, PixelFormat::Rgb565, PixelFormat::Rgb24, PixelFormat::Argb32])
}

proptest! {
    #[test]
    fn lines_of_a_rectangle_keep_its_left_edge(x in any::<u32>(), y in any::<u32>(), line in any::<u32>()) {
        let corner = Corner(Point { x, y });
        prop_assert_eq!(corner.line(line), Point { x, y: y.wrapping_add(line) });
        prop_assert_eq!(corner.on_byte(NonZeroU32::MIN), true);
    }

    #[test]
    fn a_run_with_skipped_pixels_covers_them(count in 0u32..1000, skipped in 0u32..8, index in 0u32..1000, in_byte in prop::sample::select(vec![1u32, 2, 8])) {
        prop_assert_eq!(Skipped(skipped).covering(count), count.wrapping_add(skipped));
        prop_assert_eq!(Skipped(skipped).at(index), index.wrapping_add(skipped));
        let in_byte = NonZeroU32::new(in_byte).unwrap_or(NonZeroU32::MIN);
        let rounded = whole_bytes(count, in_byte);
        prop_assert!(rounded >= count && rounded.checked_rem(in_byte.get()) == Some(0) && rounded < count.wrapping_add(in_byte.get()));
    }

    #[test]
    fn upended_rows_run_from_the_bottom_up(width in 1u32..512, height in 1u32..64, x in 0u32..512, y in 0u32..64, bits in any::<u32>()) {
        let plane = Plane::upended(Size { width, height }, bits);
        let (at, _) = plane.byte_of(Point { x, y });
        let from_bottom = height.wrapping_sub(1).wrapping_sub(y);
        prop_assert_eq!(at, bits.wrapping_add(from_bottom.wrapping_mul(width).wrapping_add(x).wrapping_mul(4)));
    }

    #[test]
    fn a_row_holds_its_pixels_and_the_next_row_is_a_stride_further(format in format(), width in 1u32..512, height in 1u32..64, x in 0u32..512, y in 0u32..64, scan0 in any::<u32>()) {
        let (stride, size) = packed_size(format, Size { width, height }).ok_or_else(|| TestCaseError::reject("too large"))?;
        let plane = Plane { format, width, height, stride, scan0 };
        prop_assert_eq!(size, stride.wrapping_mul(height));
        prop_assert!(u64::from(stride).wrapping_mul(8) >= u64::from(width).wrapping_mul(u64::from(format.bits())));
        let (here, before) = plane.byte_of(Point { x, y });
        let (below, again) = plane.byte_of(Point { x, y: y.wrapping_add(1) });
        prop_assert_eq!((below, again), (here.wrapping_add(stride), before));
        prop_assert!(u32::try_from(plane.span(x)).is_ok_and(|bytes| bytes <= x.wrapping_mul(4)));
    }
}

proptest! {
    #[test]
    fn a_given_bitmap_needs_a_size_and_an_aligned_stride(width in -3i32..3, height in -3i32..3, stride in 0u32..40) {
        let answer = given(Size { width, height }, stride);
        let invalid = width == 0 || height == 0 || stride.checked_rem(4) != Some(0);
        prop_assert_eq!(answer == Given::Invalid, invalid);
        prop_assert_eq!(answer == Given::Negative, !invalid && (width < 0 || height < 0));
    }

    #[test]
    fn a_palette_holds_its_header_and_at_least_one_color(colors in 0usize..1000) {
        let bytes = palette_bytes(colors);
        prop_assert!(bytes >= 12);
        prop_assert_eq!(palette_bytes(colors.saturating_add(1)).saturating_sub(bytes), if colors == 0 { 0 } else { 4 });
    }
}
