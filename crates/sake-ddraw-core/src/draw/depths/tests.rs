use proptest::prelude::*;

use super::{drawn_depth, hal_depth};
use crate::borrow::bench::surface;
use crate::faces::SurfaceVersion;

proptest! {
    #[test]
    fn ddraw_viewports_keep_their_size(x in 0u32..1000, y in 0u32..1000, width in 0u32..1000, height in 0u32..1000) {
        let mut device = crate::create::device::made_on(0);
        device.viewport = [x, y, width, height, 0, 0];
        let rect = device.view_rect();
        prop_assert_eq!(rect.right.saturating_sub(rect.left).cast_unsigned(), width);
        prop_assert_eq!(rect.bottom.saturating_sub(rect.top).cast_unsigned(), height);
    }

    #[test]
    fn ddraw_only_depth_surfaces_have_a_drawn_depth(bits in 0u32..64) {
        let mut plain = surface(0, SurfaceVersion::Seventh);
        plain.described.flags = 0x400;
        plain.described.bits = bits;
        prop_assert_eq!(drawn_depth(&plain).is_ok(), bits == 16 || bits == 32);
        prop_assert!(hal_depth(&surface(0, SurfaceVersion::Seventh)).is_none());
    }
}
