//! 画素ごとの色の変え方の性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::Tone;
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;

proptest! {
    #[test]
    fn neutral_tones_keep_pixels(pixel in any::<[u8; 4]>()) {
        for tone in [Tone::Saturation(Real::ONE), Tone::Opacity(Real::ONE), Tone::Hue(Real::ZERO)] {
            prop_assert_eq!(tone.applied(pixel), pixel);
        }
        let [_, _, _, alpha] = pixel;
        for tone in [Tone::Saturation(Real::ZERO), Tone::Grayscale] {
            let [blue, green, red, made] = tone.applied(pixel);
            prop_assert!(blue == green && green == red && made == alpha);
        }
    }

    #[test]
    fn inverting_twice_restores(alpha in any::<u8>(), color in any::<[u8; 3]>()) {
        let [blue, green, red] = color.map(|held| held.min(alpha));
        let pixel = [blue, green, red, alpha];
        prop_assert_eq!(Tone::Invert.applied(Tone::Invert.applied(pixel)), pixel);
    }

    #[test]
    fn images_are_toned_pixel_by_pixel(pixel in any::<[u8; 4]>()) {
        let format = Format { code: BGRA, alpha: PREMULTIPLIED };
        let Some(mut image) = Image::new([2, 1], format) else { return Err(TestCaseError::fail("too large")) };
        image.paint(Point { x: 1, y: 0 }, pixel);
        let made = Tone::Invert.toned(&image);
        prop_assert_eq!(made.color(Point { x: 1, y: 0 }), Some(Tone::Invert.applied(pixel)));
        prop_assert_eq!(made.pixels(), [2, 1]);
    }

    #[test]
    fn premultiplying_undoes_unpremultiplying(alpha in 1u8.., color in any::<[u8; 3]>()) {
        let [blue, green, red] = color.map(|held| held.min(alpha));
        let pixel = [blue, green, red, alpha];
        prop_assert_eq!(Tone::Premultiply.applied(Tone::Unpremultiply.applied(pixel)), pixel);
    }
}
