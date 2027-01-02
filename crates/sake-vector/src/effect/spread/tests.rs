//! 入力を広げるエフェクトの性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Extend, Spread, Window};
use crate::form::{BGRA, Format, PREMULTIPLIED};
use crate::image::{Area, Image};

const EDGES: [Extend; 3] = [Extend::Clamp, Extend::Wrap, Extend::Mirror];

proptest! {
    #[test]
    fn sources_stay_inside(x in any::<i32>(), y in any::<i32>(), width in 1u32..50, height in 1u32..50, across in 0usize..3, down in 0usize..3) {
        let size = Point { x: width, y: height };
        let (Some(a), Some(b)) = (EDGES.get(across), EDGES.get(down)) else { return Err(TestCaseError::fail("edge")) };
        let held = Spread::Border([*a, *b]).source(Point { x, y }, size);
        prop_assert!(held.is_some_and(|at| at.x < width && at.y < height));
        let tile = Spread::Tile([0, 0, 100, 100]).source(Point { x, y }, size);
        prop_assert!(tile.is_none_or(|at| at.x < width && at.y < height));
    }

    #[test]
    fn windows_read_the_sources(left in -10i32..10, pixel in any::<[u8; 4]>()) {
        let format = Format { code: BGRA, alpha: PREMULTIPLIED };
        let Some(mut image) = Image::new([1, 1], format) else { return Err(TestCaseError::fail("too large")) };
        image.paint(Point { x: 0, y: 0 }, pixel);
        let window = Window { origin: [left, 0], area: Area { left: 0, top: 0, right: 3, bottom: 1 } };
        let made = Spread::Border([Extend::Clamp; 2]).laid(&image, window);
        let far = Point { x: 2, y: 0 };
        let read = made.and_then(|made| made.color(far));
        prop_assert_eq!(read, Some(pixel));
        let one = Spread::Tile([0, 0, 100, 100]).laid(&image, window);
        let expected = if 0i32.saturating_sub(left).rem_euclid(100) == 0 { pixel } else { [0; 4] };
        let near = Point { x: 0, y: 0 };
        let read = one.and_then(|made| made.color(near));
        prop_assert_eq!(read, Some(expected));
    }
}
