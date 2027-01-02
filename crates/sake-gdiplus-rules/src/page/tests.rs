//! 単位と倍率の性質。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::{DOTS, Length, Page, Shift, Unit};
use crate::Point;
use crate::arithmetic::Arithmetic;

fn unit() -> impl Strategy<Value = Unit> {
    (1u32..=6).prop_map(|number| Unit::of(number).unwrap())
}

proptest! {
    #[test]
    fn the_lowered_dots_are_not_above_the_exact_ones(unit in unit(), scale in 1.0e-3_f32..1.0e3) {
        let made = Page { unit, scale: Real::from_bits(scale.to_bits()) }.dots_in(Arithmetic::Lowered);
        let exact = match unit.per_inch() {
            Some(per_inch) => f64::from(scale) * 96.0 / f64::from(f32::from_bits(per_inch.bits())),
            None if unit == Unit::Display => 1.0,
            None => f64::from(scale),
        };
        prop_assert!(f64::from(f32::from_bits(made.bits())) <= exact);
    }

    #[test]
    fn a_unit_keeps_its_number(number in any::<u32>()) {
        match Unit::of(number) {
            Some(unit) => prop_assert_eq!(unit.number(), number),
            None => prop_assert!(!(1..=6).contains(&number)),
        }
    }

    #[test]
    fn an_empty_rectangle_misses(unit in unit(), x in -1000i32..1000, y in -1000i32..1000, scale in 1i32..16) {
        let page = Page { unit, scale: Real::from_int(scale) };
        prop_assert!(page.misses([Real::from_int(x), Real::from_int(y), Real::ZERO, Real::ONE]));
        prop_assert!(page.misses([Real::from_int(x), Real::from_int(y), Real::ONE, Real::ZERO]));
    }
}

fn finite() -> impl Strategy<Value = Real> {
    (-100_000i32..100_000).prop_map(Real::from_int)
}

proptest! {
    #[test]
    fn a_length_without_inches_keeps_its_size(value in finite(), dots in finite(), unit in prop_oneof![Just(0u32), Just(1), Just(2)]) {
        let length = Length { value, unit };
        prop_assert_eq!(length.per_inch(), None);
        prop_assert_eq!(length.sized(dots), value);
        prop_assert_eq!(length.pixels(dots), None);
        prop_assert_eq!(length.em(dots), value * dots);
    }

    #[test]
    fn inches_scale_by_the_resolution(value in finite(), dots in 1i32..64) {
        let length = Length { value, unit: Unit::Inch.number() };
        let dots = Real::from_int(dots);
        prop_assert_eq!(length.pixels(dots), Some(value * dots));
        prop_assert_eq!(length.em(dots), value * DOTS);
        prop_assert_eq!(length.sized(Real::ONE), value * DOTS);
        prop_assert_eq!(length.stroked(dots), value * DOTS);
        prop_assert_eq!(Length { value, unit: 0 }.stroked(dots), value * dots);
    }
}

proptest! {
    #[test]
    fn a_whole_shift_moves_only_the_corner(x in -1000i32..1000, y in -1000i32..1000, width in 0i32..100, dots in 1i32..8) {
        let shift = Shift { zoom: Real::ONE, by: Point { x: Real::from_int(x), y: Real::from_int(y) } };
        let dots = Real::from_int(dots);
        prop_assert!(shift.whole_pixels(dots));
        let size = Real::from_int(width);
        let moved = shift.moved([Real::ZERO, Real::ZERO, size, size]);
        prop_assert_eq!(moved, [Real::from_int(x), Real::from_int(y), size, size]);
    }

    #[test]
    fn half_a_pixel_is_not_whole(x in -1000i32..1000) {
        let half = Real::from_int(x) + Real::from_int(1) / Real::from_int(2);
        let shift = Shift { zoom: Real::ONE, by: Point { x: half, y: Real::ZERO } };
        prop_assert!(!shift.whole_pixels(Real::ONE));
    }
}
