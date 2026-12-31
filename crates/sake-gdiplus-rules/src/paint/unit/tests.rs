use proptest::prelude::*;
use sake_vector::real::Real;

use super::{PIXEL, Source, source_pixels};

proptest! {
    #[test]
    fn a_length_unit_scales_the_part_exactly(times in 0i32..200, unit in 0u32..9) {
        // 単位の分母の倍数の長さは割り切れる。
        let (numerator, denominator) = match unit {
            3 => (4, 3),
            4 => (96, 1),
            5 => (8, 25),
            6 => (480, 127),
            _ => (1, 1),
        };
        let part = [Real::from_int(times.saturating_mul(denominator)); 4];
        let found = source_pixels(unit, part);
        if unit == PIXEL {
            prop_assert_eq!(found, Source::Pixels(part));
        } else if (3..=6).contains(&unit) {
            prop_assert_eq!(found, Source::Pixels([Real::from_int(times.saturating_mul(numerator)); 4]));
        } else {
            prop_assert_eq!(found, Source::Invalid);
        }
    }
}
