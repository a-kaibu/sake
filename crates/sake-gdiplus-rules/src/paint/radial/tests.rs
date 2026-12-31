use proptest::prelude::*;
use sake_geom::Point as Pixel;
use sake_vector::real::Real;

use super::Radial;
use crate::Point;
use crate::path_gradient::{CLAMP, Fresh, PathGradient};

proptest! {
    #[test]
    fn the_center_takes_its_color_and_outside_stays_clear(half in 4i32..100, color in 0u32..=0x00ff_ffff) {
        let at = |x: i32, y: i32| Point { x: Real::from_int(x), y: Real::from_int(y) };
        let size = half.saturating_mul(2);
        let points = vec![at(0, 0), at(size, 0), at(size, size), at(0, size)];
        let opaque = color | 0xff00_0000;
        let brush = PathGradient::around(&points, Fresh { color: opaque, wrap: CLAMP }).map(|brush| brush.outlined(points));
        let radial = brush.as_ref().and_then(Radial::new);
        let middle = u32::try_from(half).unwrap_or_default();
        let beyond = u32::try_from(size).unwrap_or_default().saturating_add(1);
        prop_assert_eq!(radial.as_ref().map(|radial| (radial.at(Pixel { x: middle, y: middle }), radial.at(Pixel { x: beyond, y: middle }))), Some((opaque, 0)));
    }
}
