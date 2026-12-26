//! 塗る範囲の計算の性質。

use proptest::prelude::*;

use super::{bounds, device, moved};
use crate::matrix::{IDENTITY, Matrix};
use crate::real::Real;

/// 有限の小さい整数の数。単精度で正確。
fn small() -> impl Strategy<Value = Real> {
    (-64..64_i32).prop_map(Real::from_int)
}

/// 整数の要素の行列。
fn matrix() -> impl Strategy<Value = Matrix> {
    [small(), small(), small(), small(), small(), small()]
}

proptest! {
    #[test]
    fn at_96_dots_the_matrix_is_unchanged(found in matrix()) {
        prop_assert_eq!(device(found, [Real::of(96.0); 2]), found);
    }

    #[test]
    fn the_identity_moves_nothing(point in [small(), small()]) {
        prop_assert_eq!(moved(IDENTITY, point), point);
    }

    #[test]
    fn the_bounds_hold_every_moved_corner(found in matrix(), [left, top, right, bottom] in [small(), small(), small(), small()]) {
        let [low_x, low_y, high_x, high_y] = bounds(found, [left, top, right, bottom]);
        for corner in [[left, top], [right, top], [right, bottom], [left, bottom]] {
            let [x, y] = moved(found, corner);
            prop_assert!(low_x.at_most(x) && x.at_most(high_x) && low_y.at_most(y) && y.at_most(high_y));
        }
    }
}
