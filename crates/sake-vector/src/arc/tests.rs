//! 曲線の線の性質。

use proptest::prelude::*;

use super::{Arc, raised_quadratic};
use crate::figure::Piece;
use crate::real::Real;

/// 小さい整数の点。
fn point() -> impl Strategy<Value = [Real; 2]> {
    [(-64..64_i32).prop_map(Real::from_int), (-64..64_i32).prop_map(Real::from_int)]
}

proptest! {
    #[test]
    fn a_raised_quadratic_ends_where_it_was_told(from in point(), pull in point(), end in point()) {
        let Piece::Curve(curve) = raised_quadratic(from, [pull, end]) else { return Err(TestCaseError::fail("a line")) };
        prop_assert_eq!(curve.last(), Some(&end));
    }

    #[test]
    fn an_arc_ends_where_it_was_told(start in point(), end in point(), radii in point(), clockwise in any::<bool>(), large in any::<bool>()) {
        let arc = Arc { end, radii, angle: Real::ZERO, clockwise, large };
        let pieces = arc.pieces(start);
        if start == end {
            prop_assert!(pieces.is_empty());
        } else {
            let last = pieces.last().map(Piece::last);
            prop_assert_eq!(last, Some(end));
        }
    }
}
