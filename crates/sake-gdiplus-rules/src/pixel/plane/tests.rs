use super::{Plane, packed_size};
use crate::pixel::format::PixelFormat;
use proptest::prelude::*;
use sake_geom::{Point, Size};

fn format() -> impl Strategy<Value = PixelFormat> {
    prop::sample::select(vec![PixelFormat::Index1, PixelFormat::Index4, PixelFormat::Index8, PixelFormat::Rgb565, PixelFormat::Rgb24, PixelFormat::Argb32])
}

proptest! {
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
