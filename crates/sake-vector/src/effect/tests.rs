//! エフェクトの画素の性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Recolor, flood};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;

proptest! {
    #[test]
    fn identity_keeps_premultiplied_pixels(alpha in any::<u8>(), seeds in any::<[u8; 3]>()) {
        let [blue, green, red] = seeds.map(|seed| seed.min(alpha));
        let pixel = [blue, green, red, alpha];
        prop_assert_eq!(Recolor::IDENTITY.applied(pixel), pixel);
    }

    #[test]
    fn flood_colors_are_not_multiplied(color in any::<[u8; 4]>()) {
        let values = color.map(|held| Real::of(f32::from(held) / 255.0));
        let [red, green, blue, alpha] = color;
        prop_assert_eq!(flood(values), [blue, green, red, alpha]);
    }

    #[test]
    fn only_finite_matrices_pass(row in 0..5_usize, column in 0..4_usize, bits in any::<u32>()) {
        let mut matrix = Recolor::IDENTITY;
        matrix.0[row][column] = Real::from_bits(bits);
        prop_assert_eq!(matrix.is_finite(), f32::from_bits(bits).is_finite());
    }

    #[test]
    fn images_are_recolored_pixel_by_pixel(pixel in any::<[u8; 4]>(), x in 0..3_u32, y in 0..2_u32, halved in 0..2_u32) {
        let Some(mut image) = Image::new([3, 2], Format { code: BGRA, alpha: PREMULTIPLIED }) else { return Err(TestCaseError::fail("too large")) };
        image.paint(Point { x, y }, pixel);
        let mut matrix = Recolor::IDENTITY;
        if halved == 1 {
            matrix.0[3][3] = Real::HALF;
        }
        let made = matrix.recolored(&image);
        prop_assert_eq!(made.pixels(), image.pixels());
        prop_assert_eq!(made.color(Point { x, y }), Some(matrix.applied(pixel)));
    }
}
