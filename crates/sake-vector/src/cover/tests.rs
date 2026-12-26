//! 塗る範囲の計算の性質。

use proptest::prelude::*;

use super::{Edges, bounds, device, hinted, moved};
use crate::matrix::{IDENTITY, Matrix};
use crate::real::Real;

fn quarter(value: i32) -> Real {
    Real::from_int(value) * Real::of(0.25)
}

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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn hinted_rules_sit_on_pixel_edges(corner in [-400..400_i32, -400..400_i32], size in [0..80_i32, 0..80_i32], scale in 1..9_i32) {
        let [x, y] = corner.map(quarter);
        let [width, height] = size.map(quarter);
        let matrix: Matrix = [quarter(scale), Real::ZERO, Real::ZERO, quarter(scale), Real::ZERO, Real::ZERO];
        let rect: Edges = [x, y, x + width, y + height];
        let snapped = hinted(matrix, rect).ok_or_else(|| TestCaseError::fail("upright"))?;
        for (edge, was) in snapped.into_iter().zip(bounds(matrix, rect)).take(3) {
            prop_assert_eq!(edge, Real::from_int(edge.floored()));
            prop_assert!(!edge.at_most(was - Real::HALF) && edge.at_most(was + Real::HALF));
        }
        let [_, top, _, bottom] = snapped;
        prop_assert_eq!(bottom, Real::from_int(bottom.floored()));
        prop_assert!((top + Real::ONE).at_most(bottom));
    }

    #[test]
    fn slanted_or_endless_rules_are_left(shear in 1..100_i32) {
        let mut matrix = IDENTITY;
        matrix[1] = quarter(shear);
        prop_assert_eq!(hinted(matrix, [Real::ZERO, Real::ZERO, Real::ONE, Real::ONE]), None);
        prop_assert_eq!(hinted(IDENTITY, [Real::ZERO, Real::ZERO, Real::of(f32::INFINITY), Real::ONE]), None);
    }
}
