//! エフェクトの画素の性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Above, Recolor, composed, cropping, flood, overlap};
use crate::blit::Composite;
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

    #[test]
    fn crop_areas_are_sorted_whole_pixels(edges in any::<[i16; 4]>(), fraction in 0..4_usize) {
        let [left, top, right, bottom] = edges.map(i32::from);
        let rect = edges.map(|edge| Real::of(f32::from(edge)));
        prop_assert_eq!(cropping(rect), Some([left.min(right), top.min(bottom), left.max(right), top.max(bottom)]));
        let mut uneven = rect;
        uneven[fraction] = Real::of(f32::from(edges[fraction]) + 0.5);
        prop_assert_eq!(cropping(uneven), None);
        let far = Real::of(f32::MAX);
        prop_assert_eq!(cropping([far.minus(), far.minus(), far, far]), Some([i32::MIN, i32::MIN, i32::MAX, i32::MAX]));
    }

    #[test]
    fn overlaps_are_inside_both(first in any::<[i8; 4]>(), second in any::<[i8; 4]>(), x in any::<i8>(), y in any::<i8>()) {
        let inside = |[left, top, right, bottom]: [i32; 4]| (left..right).contains(&i32::from(x)) && (top..bottom).contains(&i32::from(y));
        let (first, second) = (first.map(i32::from), second.map(i32::from));
        prop_assert_eq!(inside(overlap(first, second)), inside(first) && inside(second));
    }

    #[test]
    fn composed_pixels_follow_the_mode(number in 0..13_usize, under in any::<[u8; 4]>(), over in any::<[u8; 4]>(), x in 0..3_u32, y in 0..3_u32) {
        let mode = Composite::ALL[number];
        let format = Format { code: BGRA, alpha: PREMULTIPLIED };
        let (Some(mut below), Some(mut above)) = (Image::new([3, 2], format), Image::new([2, 3], format)) else { return Err(TestCaseError::fail("too large")) };
        below.paint(Point { x, y }, under);
        above.paint(Point { x, y }, over);
        let Some(made) = composed(mode, &below, Above::Picture(&above)) else { return Err(TestCaseError::fail("too large")) };
        prop_assert_eq!(made.pixels(), [3, 3]);
        let at = Point { x, y };
        let lower = if y < 2 { under } else { [0; 4] };
        let expected = if x < 2 { mode.mix(over, lower) } else if mode == Composite::BoundedCopy { lower } else { mode.mix([0; 4], lower) };
        prop_assert_eq!(made.color(at), Some(expected));
        let Some(tinted) = composed(mode, &below, Above::Solid(over)) else { return Err(TestCaseError::fail("too large")) };
        prop_assert_eq!(tinted.pixels(), below.pixels());
    }
}
