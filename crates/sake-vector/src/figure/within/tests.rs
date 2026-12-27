use proptest::prelude::*;

use super::{around, inside};
use crate::real::Real;

proptest! {
    /// 点の並びを囲む組は、どの点も含み、縁はどれかの点を通る。
    #[test]
    fn a_box_holds_its_points(points in prop::collection::vec((-1.0e6f32..1.0e6, -1.0e6f32..1.0e6), 1..12)) {
        let points: Vec<[Real; 2]> = points.into_iter().map(|(x, y)| [Real::of(x), Real::of(y)]).collect();
        let [left, top, right, bottom] = around(points.iter().copied());
        prop_assert!(inside([left, top, right, bottom], points.iter().copied()));
        prop_assert!(points.iter().any(|[x, _]| x.equals(left)) && points.iter().any(|[x, _]| x.equals(right)));
        prop_assert!(points.iter().any(|[_, y]| y.equals(top)) && points.iter().any(|[_, y]| y.equals(bottom)));
    }
}
