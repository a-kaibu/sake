use super::{PerUnit, bounding};
use crate::Point;
use crate::matrix::Matrix;
use crate::stroke::moved_ends;
use proptest::prelude::*;
use sake_vector::real::Real;

fn rect() -> impl Strategy<Value = [i16; 4]> {
    [-500i16..500, -500i16..500, 0i16..500, 0i16..500]
}

fn real(rect: [i16; 4]) -> [Real; 4] {
    rect.map(|value| Real::from_int(i32::from(value)))
}

/// 二つの長方形の値が同じか。
fn same(one: [Real; 4], other: [Real; 4]) -> bool {
    one.iter().zip(other).all(|(one, other)| one.equals(other))
}

proptest! {
    #[test]
    fn a_rectangle_bounds_itself(one in rect()) {
        prop_assert!(same(bounding(&[real(one)]), real(one)));
        prop_assert!(same(bounding(&[real(one), real(one)]), real(one)));
    }

    #[test]
    fn the_bounds_reach_from_the_least_corner_to_the_greatest(one in rect(), other in rect()) {
        let [left, top, width, height] = bounding(&[real(one), real(other)]);
        let [x, y, w, h] = one.map(i32::from);
        let [u, v, s, t] = other.map(i32::from);
        let right = x.wrapping_add(w).max(u.wrapping_add(s));
        let bottom = y.wrapping_add(h).max(v.wrapping_add(t));
        prop_assert!(left.equals(Real::from_int(x.min(u))) && top.equals(Real::from_int(y.min(v))));
        prop_assert!(width.equals(Real::from_int(right.wrapping_sub(x.min(u)))));
        prop_assert!(height.equals(Real::from_int(bottom.wrapping_sub(y.min(v)))));
    }

    #[test]
    fn whole_ends_are_their_own_pixels(one in rect(), dots in 1i16..5) {
        let unit = PerUnit(Real::from_int(i32::from(dots)));
        let [x, y, w, h] = one.map(i32::from);
        let scaled = |value: i32| value.wrapping_mul(i32::from(dots));
        prop_assert_eq!(unit.pixel_ends(real(one)), [scaled(x), scaled(y), scaled(x.wrapping_add(w)), scaled(y.wrapping_add(h))]);
    }

    #[test]
    fn a_rectangle_of_ends_is_measured_in_the_units(one in rect()) {
        let [x, y, w, h] = one;
        let ends = real([x, y, x.wrapping_add(w), y.wrapping_add(h)]);
        prop_assert!(same(PerUnit(Real::ONE).rect_of(ends), real(one)));
    }
}

proptest! {
    #[test]
    fn moving_nothing_under_the_identity_only_changes_the_unit(x in -1000i32..1000, y in -1000i32..1000, width in 0i32..1000, height in 0i32..1000, dots in 1i32..8) {
        let number = Real::from_int;
        let unit = PerUnit(number(dots));
        let rect = [number(x), number(y), number(width), number(height)];
        let [a, b, c, d] = unit.corners(&Matrix::IDENTITY, rect);
        let [left, top, across, down] = unit.scaled(rect);
        prop_assert!(a.x.equals(left) && a.y.equals(top) && c.x.equals(left + across) && c.y.equals(top + down));
        prop_assert!(b.y.equals(top) && d.x.equals(left));
        let step = unit.step(&Matrix::IDENTITY, Point { x: number(x), y: number(y) });
        prop_assert!(step.x.equals(left) && step.y.equals(top));
    }

    #[test]
    fn integer_ends_move_by_the_shift(x in -1000i32..1000, y in -1000i32..1000, by in -100i32..100) {
        let number = Real::from_int;
        let shift = Point { x: number(by), y: number(by) };
        let [from, to] = moved_ends([(x, y), (y, x)].map(|(x, y)| Point { x: Real::from_int(x), y: Real::from_int(y) }), (number(1), shift));
        prop_assert!(from.x.equals(number(x.wrapping_add(by))) && from.y.equals(number(y.wrapping_add(by))));
        prop_assert!(to.x.equals(from.y) && to.y.equals(from.x));
    }
}
