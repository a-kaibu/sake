use super::{Quad, Spot, Warp};
use crate::matrix::Matrix;
use sake_geom::Point;
use proptest::prelude::*;

fn spot() -> impl Strategy<Value = Spot> {
    (any::<u8>(), any::<u8>()).prop_map(|(across, down)| Spot { column: 0, row: 0, across, down })
}

proptest! {
    #[test]
    fn four_equal_pixels_stay(color in any::<u32>(), spot in spot()) {
        let quad = Quad { upper: [color; 2], lower: [color; 2] };
        prop_assert_eq!(quad.blended(spot), color);
    }

    #[test]
    fn no_weight_takes_the_upper_left(upper in any::<[u32; 2]>(), lower in any::<[u32; 2]>()) {
        let [first, _] = upper;
        let made = Quad { upper, lower }.blended(Spot { column: 0, row: 0, across: 0, down: 0 });
        prop_assert_eq!(made, first);
    }

    #[test]
    fn the_identity_takes_whole_pixels(x in 0_u32..30000, y in 0_u32..30000) {
        let spot = Warp::of(&Matrix::IDENTITY).map(|warp| warp.spot(Point { x, y }));
        prop_assert_eq!(spot, Some(Spot { column: x.cast_signed(), row: y.cast_signed(), across: 0, down: 0 }));
    }
}
