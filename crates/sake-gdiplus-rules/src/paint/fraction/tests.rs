use proptest::prelude::*;
use sake_geom::Size;
use sake_vector::real::Real;

use super::{Aim, at_least_half};

proptest! {
    #[test]
    fn only_a_positive_fraction_is_a_target(width in -100_i32..100, height in -100_i32..100) {
        // 4 分の 1 ずれた位置は整数でない。
        let quarter = Real::of(0.25);
        let real = [quarter, quarter, Real::from_int(width), Real::from_int(height)];
        let target = Aim::of(real);
        prop_assert_eq!(matches!(target, Some(Aim::Fraction(_))), width > 0 && height > 0);
        prop_assert!(target.is_none_or(|target| target.boxed().is_none()));
        let whole = [width, height, width, height].map(Real::from_int);
        prop_assert!(matches!(Aim::of(whole), Some(Aim::Whole(boxed)) if boxed.width == width));
    }

    #[test]
    fn half_of_the_source_is_the_least(source in 1_u32..200, length in 0_i32..200) {
        let size = Size { width: source, height: source };
        let long = [Real::from_int(length), Real::from_int(length)];
        prop_assert_eq!(at_least_half(long, size), i64::from(length).saturating_mul(2) >= i64::from(source));
    }
}
