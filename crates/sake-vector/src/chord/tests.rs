//! 輪郭の線の計算の性質。

use proptest::prelude::*;

use super::{Bend, Edge, advanced, normal};
use crate::pen::Way;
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

/// 始め (0, 0) から向き (1, 0) の、長さ `length` の直線。曲線の役は `curve`。
fn edge(length: i32, curve: Option<Bend>) -> Edge {
    let zero = Double::ZERO;
    let origin = Way { x: zero, y: zero };
    let along = Way { x: Double::ONE, y: zero };
    let finish = Way { x: whole(length), y: zero };
    Edge { start: origin, finish, tangent: along, from: zero, to: whole(length), slip: zero, stride: Double::ONE, unit: Double::ONE, turn: [zero; 2], direction: along, length: whole(length), curve, ahead: zero, place: zero, held: [zero; 2], skipped: false, round: false }
}

proptest! {
    #[test]
    fn a_point_on_a_line_is_its_distance_along(length in 1..100_i32, distance in 0..100_i32) {
        let found = edge(length, None).point_after(whole(distance));
        prop_assert!(found.x.equals(whole(distance)) && found.y.equals(Double::ZERO));
    }

    #[test]
    fn a_curve_turns_from_its_entry_to_its_exit(length in 1..100_i32) {
        let up = Way { x: Double::ZERO, y: Double::ONE };
        let across = Way { x: Double::ONE, y: Double::ZERO };
        let bend = Bend { entry: across, exit: up, first: true, last: true };
        let found = edge(length, Some(bend));
        prop_assert_eq!(found.entry(), across);
        prop_assert_eq!(found.exit(), up);
        prop_assert_eq!(found.heading_after(bend, Double::ZERO), across);
        prop_assert_eq!(found.heading_after(bend, whole(length)), up);
    }

    #[test]
    fn a_line_keeps_its_tangent(length in 1..100_i32) {
        let found = edge(length, None);
        prop_assert_eq!(found.entry(), found.tangent);
        prop_assert_eq!(found.exit(), found.tangent);
    }
}
