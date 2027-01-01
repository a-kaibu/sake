//! Crop と 2D アフィン変換の性質。

use proptest::prelude::*;
use sake_geom::Point;
use sake_num::Clamped as _;

use super::{Scaling, Choice, Given, Sampling, Trim, Warp, cropped, cropping, quarters, warped};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;

/// 画素ごとに色の違う 3x2 の画。
fn picture(seed: u8) -> Option<Image> {
    let mut image = Image::new([3, 2], Format { code: BGRA, alpha: PREMULTIPLIED })?;
    for y in 0..2 {
        for x in 0..3 {
            let value = seed.wrapping_add(u8::clamped(x).wrapping_add(u8::clamped(y).wrapping_mul(3)).wrapping_mul(37));
            image.paint(Point { x, y }, [value, value / 2, value / 3, value]);
        }
    }
    Some(image)
}

/// 値の行列。
fn matrix(values: [f32; 6]) -> Given {
    Given { matrix: values.map(Real::of) }
}

proptest! {
    #[test]
    fn scaling_keeps_its_center(sx in prop::sample::select(vec![-1.0f32, 0.0, 0.5, 1.0, 2.0, 3.0]), cx in -4i8..5) {
        let center = Real::of(f32::from(cx));
        let warp = Scaling { scale: [Real::of(sx), Real::ONE], center: [center, center] }.warp();
        prop_assert_eq!(warp.is_some(), [0.5, 1.0, 2.0].contains(&sx));
        let unmoved = Scaling { scale: [Real::ONE; 2], center: [center, center] }.warp();
        prop_assert_eq!(unmoved, Some(Warp::IDENTITY));
    }

    #[test]
    fn quarters_are_exact(steps in any::<i16>(), odd in 1..4_i16) {
        let value = Real::of(f32::from(steps) * 0.25);
        prop_assert_eq!(quarters(value), Some(i32::from(steps)));
        let uneven = f32::from(steps) * 0.25 + f32::from(odd) * 0.0625;
        prop_assert_eq!(quarters(Real::of(uneven)), None);
    }

    #[test]
    fn crop_areas_are_sorted_quarters(edges in any::<[i16; 4]>()) {
        let [left, top, right, bottom] = edges.map(|edge| i32::from(edge).saturating_mul(4));
        prop_assert_eq!(cropping(edges.map(|edge| Real::of(f32::from(edge)))), Some([left.min(right), top.min(bottom), left.max(right), top.max(bottom)]));
        let far = Real::of(f32::MAX);
        prop_assert_eq!(cropping([far.minus(), far.minus(), far, far]), Some([i32::MIN, i32::MIN, i32::MAX, i32::MAX]));
    }

    #[test]
    fn cropped_pixels_follow_the_coverage(seed in any::<u8>(), left in -2..14_i32, x in 0..3_u32, hard in any::<bool>()) {
        let Some(image) = picture(seed) else { return Err(TestCaseError::fail("too large")) };
        let trim = Trim { area: [left, i32::MIN, i32::MAX, i32::MAX], hard };
        let Some(made) = cropped(&image, trim) else { return Err(TestCaseError::fail("too large")) };
        let at = Point { x, y: 0 };
        let start = i32::clamped(x).saturating_mul(4);
        let covered = if hard { 4 } else { start.saturating_add(4).saturating_sub(left).clamp(0, 4) };
        let share = if start.saturating_add(2) > left { covered } else { 0 };
        let quarter = f32::from(u8::clamped(u32::clamped(share))) * 0.25;
        // 期待の値は単精度で掛けて、同じ近さなら偶数へ丸める。
        let expected = image.color(at).map(|pixel| pixel.map(|value| u8::clamped(Real::of(f32::from(value) * quarter).nearest().max(0).cast_unsigned())));
        prop_assert_eq!(made.color(at), expected);
    }

    #[test]
    fn nearest_hard_is_unmeasured(nearest in any::<bool>(), hard in any::<bool>()) {
        prop_assert_eq!(Sampling::of(Choice { nearest, hard }).is_none(), nearest && hard);
    }

    #[test]
    fn only_measured_matrices_warp(values in prop::sample::select(vec![0.0f32, 0.5, -0.5, 1.0, -1.0, 2.0, 1.5, 4.0]), slot in 0..4_usize) {
        let mut held = [1.0f32, 0.0, 0.0, 1.0, 0.25, -0.5];
        held[slot] = values;
        let diagonal = slot == 0 || slot == 3;
        let fits = if diagonal { [0.5, -0.5, 1.0, -1.0, 2.0].contains(&values) } else { values == 0.0 };
        prop_assert_eq!(Warp::of(matrix(held)).is_some(), fits);
    }

    #[test]
    fn the_identity_keeps_the_picture(seed in any::<u8>(), x in 0..3_u32, y in 0..2_u32, nearest in any::<bool>()) {
        let Some(image) = picture(seed) else { return Err(TestCaseError::fail("too large")) };
        let sampling = if nearest { Sampling::Nearest } else { Sampling::Linear };
        let Some((made, [left, top])) = warped(&image, Warp::IDENTITY, sampling) else { return Err(TestCaseError::fail("too large")) };
        prop_assert_eq!([left, top], [-1, -1]);
        prop_assert_eq!(made.color(Point { x: x.saturating_add(1), y: y.saturating_add(1) }), image.color(Point { x, y }));
        prop_assert_eq!(made.color(Point { x: 0, y: 0 }), Some([0; 4]));
        let turned = Warp::of(matrix([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]));
        prop_assert!(turned.is_some_and(|warp| warped(&image, warp, Sampling::Hard).is_none() && warped(&image, warp, Sampling::Linear).is_some()));
    }
}
