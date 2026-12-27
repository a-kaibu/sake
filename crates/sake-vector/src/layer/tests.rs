//! レイヤーの覆う範囲の性質。

use proptest::prelude::*;
use sake_geom::Point;

use crate::image::Area;
use crate::matrix::IDENTITY;
use crate::paint::Canvas;
use crate::real::Real;

const SIDE: u32 = 16;

proptest! {
    /// 整数の縁の範囲だけのレイヤーは、中の画素を全て覆い、外の画素を覆わない。
    #[test]
    fn whole_pixel_bounds_cover_their_pixels(left in 0..SIDE, top in 0..SIDE, width in 0..SIDE, height in 0..SIDE, smooth in any::<bool>()) {
        let canvas = Canvas { pixels: [SIDE; 2], area: Area::whole([SIDE; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth };
        let (right, bottom) = (left.saturating_add(width), top.saturating_add(height));
        let bounds = [left, top, right, bottom].map(|at| Real::from_int(at.cast_signed()));
        let layer = canvas.layer(Some(bounds), None, 255).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let covered = (left..right).contains(&x) && (top..bottom).contains(&y);
            let within = (layer.area.left..layer.area.right).contains(&x) && (layer.area.top..layer.area.bottom).contains(&y);
            let level = if within { layer.level(Point { x, y }) } else { 0 };
            prop_assert_eq!(level, if covered { 255 } else { 0 });
        }
    }
}
