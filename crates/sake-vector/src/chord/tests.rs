//! 輪郭の線の計算の性質。

use proptest::prelude::*;

use super::{advanced, normal};
use crate::matrix::IDENTITY;
use crate::real::Real;
use crate::real::Double;

/// 整数 `value` の倍精度の数。
fn whole(value: i32) -> Double {
    Double::of(Real::from_int(value))
}

proptest! {
    #[test]
    fn a_short_step_stays_in_the_same_turn(phase in 0..100_i32, distance in 0..100_i32) {
        let end = phase.strict_add(distance).strict_add(1);
        let [at, turns] = advanced(whole(phase), whole(distance), whole(end), whole(end));
        prop_assert!(at.equals(whole(phase.strict_add(distance))) && turns.equals(whole(0)));
    }

    #[test]
    fn the_normals_of_opposite_sides_are_opposite(side in 0..4_usize) {
        let near = normal(IDENTITY, side);
        let far = normal(IDENTITY, side.strict_add(2));
        prop_assert!(near.x.equals(Double::ZERO - far.x) && near.y.equals(Double::ZERO - far.y));
    }
}
