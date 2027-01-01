use proptest::prelude::*;

use super::between;
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;
use sake_geom::Point;

proptest! {
    #[test]
    fn whole_positions_keep_the_picture(color in any::<[u8; 4]>(), left in -5i16..6, top in -5i16..6, linear in any::<bool>()) {
        let Some(mut image) = Image::new([2, 2], Format { code: BGRA, alpha: PREMULTIPLIED }) else { return Err(TestCaseError::fail("too large")) };
        image.paint(Point { x: 1, y: 0 }, color);
        let offset = [left, top].map(|at| Real::of(f32::from(at)));
        let Some(made) = between(&image, offset, linear) else { return Err(TestCaseError::fail("refused")) };
        prop_assert_eq!(made.origin, [i32::from(left), i32::from(top)]);
        prop_assert_eq!(made.image.pixels(), [3, 3]);
        prop_assert_eq!(made.image.color(Point { x: 1, y: 0 }), image.color(Point { x: 1, y: 0 }));
        prop_assert_eq!(made.image.color(Point { x: 2, y: 2 }), Some([0; 4]));
    }
}
