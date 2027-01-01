//! 周りの画素を見るエフェクトの性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Convolve, Neighborhood};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;

proptest! {
    #[test]
    fn outputs_grow_with_the_window(pixel in any::<[u8; 4]>(), across in 1u32..6, down in 1u32..6, dilate in any::<bool>()) {
        let format = Format { code: BGRA, alpha: PREMULTIPLIED };
        let Some(mut image) = Image::new([1, 1], format) else { return Err(TestCaseError::fail("too large")) };
        image.paint(Point { x: 0, y: 0 }, pixel);
        let held = Neighborhood::Morphology { dilate, size: [across, down] }.laid(&image);
        let grown = [across, down];
        prop_assert!(held.as_ref().is_some_and(|(made, _)| made.pixels() == grown));
        // 一画素の画の膨張は窓の全てに広がり、収縮は一画素より大きい窓で消える。
        let kept = if dilate || grown == [1, 1] { pixel } else { [0; 4] };
        let first = Point { x: 0, y: 0 };
        let read = held.and_then(|(made, _)| made.color(first));
        prop_assert_eq!(read, Some(kept));
        let same = Neighborhood::Convolve(Convolve::IDENTITY).laid(&image);
        let middle = Point { x: 1, y: 1 };
        let read = same.and_then(|(made, _)| made.color(middle));
        prop_assert_eq!(read, Some(pixel));
        let soft = Neighborhood::Convolve(Convolve { keep_alpha: true, ..Convolve::IDENTITY }).laid(&image);
        prop_assert!(soft.is_none());
    }
}
