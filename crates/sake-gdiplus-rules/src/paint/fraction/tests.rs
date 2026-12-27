use proptest::prelude::*;
use sake_geom::Size;
use sake_vector::real::Real;

use super::{at_least_half, laid_exact};

proptest! {
    #[test]
    fn a_rectangle_is_laid_as_given(x in -100_i32..100, y in -100_i32..100, width in -5_i32..100, height in -5_i32..100) {
        let real = [x, y, width, height].map(Real::from_int);
        let laid = laid_exact(real);
        prop_assert_eq!(laid.is_some(), width > 0 && height > 0);
        if let Some([across, down]) = laid {
            let values = [across.start, down.start, across.length, down.length];
            prop_assert!(values.iter().zip(real).all(|(got, want)| got.equals(want)));
        }
    }

    #[test]
    fn half_of_the_source_is_the_least(source in 1_u32..200, length in 0_i32..200) {
        let size = Size { width: source, height: source };
        let long = [Real::from_int(length), Real::from_int(length)];
        prop_assert_eq!(at_least_half(long, size), i64::from(length).saturating_mul(2) >= i64::from(source));
    }
}
