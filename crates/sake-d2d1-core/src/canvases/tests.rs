use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn places_share_the_device_unless_they_are_bitmaps(bitmap in 1u32..100) {
        prop_assert!(!Place::Bitmap(bitmap).shares_device());
        prop_assert!(Place::Context.shares_device() && Place::Bound(bitmap).shares_device());
        prop_assert_eq!(Place::Bitmap(bitmap).bitmap(), Some(bitmap));
        prop_assert_eq!(Place::Context.bitmap(), None);
    }

    #[test]
    fn canvases_cover_the_target(width in 1u32..200, height in 1u32..200, smoothing in 0u32..2) {
        let mut target = Target::new(1, Place::Context, ([width, height], Format { code: 87, alpha: 1 }), [Real::from_int(96); 2]);
        target.state.smoothing = smoothing;
        let canvas = target.canvas();
        prop_assert_eq!(canvas.pixels, [width, height]);
        prop_assert_eq!(canvas.smooth, smoothing == 0);
    }
}
