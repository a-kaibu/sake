use super::Wrap;
use proptest::prelude::*;

proptest! {
    #[test]
    fn every_position_takes_a_pixel_of_the_image_or_the_outside_color(mode in 0_u32..8, color: u32, at: i32, length in 1_u32..64) {
        let wrap = Wrap { mode, color };
        let at = i64::from(at);
        for found in [wrap.column(at, length), wrap.row(at, length)] {
            match found {
                Some(index) => prop_assert!(index < length),
                None => prop_assert!(wrap.outside() == Some(color) && !(0..i64::from(length)).contains(&at)),
            }
        }
    }

    #[test]
    fn positions_inside_are_kept_and_the_pattern_repeats(mode in 0_u32..4, length in 1_u32..64, at in 0_u32..64, turns in -3_i64..4) {
        let wrap = Wrap { mode, color: 0 };
        let inside = at.rem_euclid(length);
        let turned = i64::from(inside).wrapping_add(i64::from(length).wrapping_mul(2).wrapping_mul(turns));
        prop_assert_eq!(wrap.column(i64::from(inside), length), Some(inside));
        prop_assert_eq!(wrap.column(turned, length), Some(inside));
        prop_assert_eq!(wrap.row(turned, length), Some(inside));
    }

    #[test]
    fn a_flipped_side_reads_backwards(length in 1_u32..64, at in 0_u32..64) {
        let inside = at.rem_euclid(length);
        let after = i64::from(length).wrapping_add(i64::from(inside));
        prop_assert_eq!(Wrap { mode: 1, color: 0 }.column(after, length), Some(length.wrapping_sub(1).wrapping_sub(inside)));
        prop_assert_eq!(Wrap { mode: 0, color: 0 }.column(after, length), Some(inside));
        prop_assert_eq!(Wrap { mode: 1, color: 0 }.row(after, length), Some(inside));
    }
}
