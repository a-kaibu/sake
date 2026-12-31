//! 算術合成の性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Pair, arithmetic};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::Image;
use crate::real::Real;

/// 一つの色で塗った 2x1 の画。
fn picture(pixel: [u8; 4]) -> Option<Image> {
    let mut image = Image::new([2, 1], Format { code: BGRA, alpha: PREMULTIPLIED })?;
    image.paint(Point { x: 0, y: 0 }, pixel);
    Some(image)
}

proptest! {
    #[test]
    fn single_terms_pick_an_input(first in any::<[u8; 4]>(), second in any::<[u8; 4]>()) {
        let (Some(a), Some(b)) = (picture(first), picture(second)) else { return Err(TestCaseError::fail("too large")) };
        let pair = Pair { first: &a, second: &b };
        let (o, i) = (Real::ZERO, Real::ONE);
        let at = Point { x: 0, y: 0 };
        prop_assert_eq!(arithmetic(pair, [o, i, o, o]).and_then(|made| made.color(at)), Some(first));
        prop_assert_eq!(arithmetic(pair, [o, o, i, o]).and_then(|made| made.color(at)), Some(second));
        let Some(wider) = Image::new([3, 1], a.format()) else { return Err(TestCaseError::fail("too large")) };
        let uneven = arithmetic(Pair { first: &a, second: &wider }, [o, i, o, o]);
        prop_assert!(uneven.is_none());
    }
}
