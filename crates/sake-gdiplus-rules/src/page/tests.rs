//! 単位と倍率の性質。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::{Page, Unit};

fn unit() -> impl Strategy<Value = Unit> {
    (1u32..=6).prop_map(|number| Unit::of(number).unwrap())
}

proptest! {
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
