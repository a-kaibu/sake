//! 曲線を点にする性質。

use proptest::prelude::*;

use super::{Mark, flattened};

/// 塗る先の中の点。
fn mark() -> impl Strategy<Value = Mark> {
    [-4096..4096_i32, -4096..4096_i32]
}

proptest! {
    #[test]
    fn the_points_end_at_the_end_of_the_curve(curve in [mark(), mark(), mark(), mark()]) {
        let [_, _, _, end] = curve;
        let points = flattened(curve, [-4096, -4096, 4096, 4096]);
        prop_assert_eq!(points.last(), Some(&end));
    }
}
