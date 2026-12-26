//! ベジェの分け方の性質。

use proptest::prelude::*;

use super::divided;
use crate::real::Real;

proptest! {
    #[test]
    fn a_curve_on_the_axis_stays_on_it(across in [-64..64_i32, -64..64_i32, -64..64_i32, -64..64_i32]) {
        let curve = across.map(|x| [Real::from_int(x), Real::ZERO]);
        for (point, _) in divided(curve, Real::of(0.25)) {
            let [_, down] = point;
            prop_assert!(down.is_zero());
        }
    }
}
