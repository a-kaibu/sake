//! 混ぜ方の性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Blend, Layers, blended};
use crate::effect::colors::Pair;
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;

/// 透けを掛けた画素。
fn covered([blue, green, red, alpha]: [u8; 4]) -> [u8; 4] {
    [blue.min(alpha), green.min(alpha), red.min(alpha), alpha]
}

proptest! {
    #[test]
    fn modes_are_numbered(number in 0u32..40) {
        prop_assert_eq!(Blend::of(number).is_some(), number < 26 && number != 4);
        prop_assert_eq!(Blend::of(0), Some(Blend::MULTIPLY));
    }

    #[test]
    fn a_clear_side_keeps_the_other(number in 0u32..26, pixel in any::<[u8; 4]>()) {
        let pixel = covered(pixel);
        let Some(mode) = Blend::of(number) else { return Ok(()) };
        prop_assert_eq!(mode.mixed(Layers { below: pixel, above: [0; 4] }), pixel);
        prop_assert_eq!(mode.mixed(Layers { below: [0; 4], above: pixel }), pixel);
    }

    #[test]
    fn images_are_blended_pixel_by_pixel(below in any::<[u8; 4]>(), above in any::<[u8; 4]>()) {
        let format = Format { code: BGRA, alpha: PREMULTIPLIED };
        let (Some(mut first), Some(mut second), Some(wider)) = (Image::new([2, 1], format), Image::new([2, 1], format), Image::new([3, 1], format)) else {
            return Err(TestCaseError::fail("too large"));
        };
        let at = Point { x: 1, y: 0 };
        first.paint(at, below);
        second.paint(at, above);
        let made = blended(Blend::MULTIPLY, Pair { first: &first, second: &second }).and_then(|made| made.color(at));
        prop_assert_eq!(made, Some(Blend::MULTIPLY.mixed(Layers { below, above })));
        let uneven = blended(Blend::MULTIPLY, Pair { first: &first, second: &wider });
        prop_assert!(uneven.is_none());
    }
}
