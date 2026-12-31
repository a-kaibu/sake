//! 色と透けを関数で移すエフェクトの性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Curve, Line, Steps, Transfer};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;

proptest! {
    #[test]
    fn identity_keeps_pixels(alpha in 1u8.., color in any::<[u8; 3]>()) {
        let [blue, green, red] = color.map(|held| held.min(alpha));
        let pixel = [blue, green, red, alpha];
        prop_assert_eq!(Transfer::Linear([Line::IDENTITY; 4]).applied(pixel), pixel);
        prop_assert_eq!(Transfer::Gamma([Curve::IDENTITY; 4]).applied(pixel), pixel);
        let off = Line { intercept: Real::ONE, slope: Real::ZERO, disabled: true };
        prop_assert_eq!(Transfer::Linear([off; 4]).applied(pixel), pixel);
    }

    #[test]
    fn default_steps_are_zero_or_one(pixel in any::<[u8; 4]>()) {
        let made = Transfer::Discrete([Steps::DEFAULT; 4]).applied(pixel);
        prop_assert!(made.into_iter().all(|held| held == 0 || held == 255));
        let [_, _, _, alpha] = pixel;
        let [_, _, _, kept] = made;
        prop_assert_eq!(kept, if alpha >= 128 { 255 } else { 0 });
    }

    #[test]
    fn images_are_moved_pixel_by_pixel(pixel in any::<[u8; 4]>()) {
        let Some(mut image) = Image::new([2, 1], Format { code: BGRA, alpha: PREMULTIPLIED }) else { return Err(TestCaseError::fail("too large")) };
        let at = Point { x: 1, y: 0 };
        image.paint(at, pixel);
        let transfer = Transfer::Discrete([Steps::DEFAULT; 4]);
        prop_assert_eq!(transfer.moved(&image).color(at), Some(transfer.applied(pixel)));
    }
}
