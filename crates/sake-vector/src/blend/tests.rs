//! 画素の混ぜ方の性質。

use proptest::prelude::*;

use super::{Blend, blended, byte, faded, restored, solid};
use crate::real::Real;

proptest! {
    #[test]
    fn a_share_of_255_is_its_byte(value in any::<u8>()) {
        prop_assert_eq!(byte(Real::from_int(i32::from(value)) / Real::of(255.0)), value);
    }

    #[test]
    fn a_byte_is_never_below_a_smaller_number_s_byte(low in -2.0..2.0_f32, more in 0.0..2.0_f32) {
        prop_assert!(byte(Real::of(low)) <= byte(Real::of(low) + Real::of(more)));
    }

    #[test]
    fn a_solid_colour_is_never_above_its_alpha(color in [-1.0..2.0_f32, -1.0..2.0_f32, -1.0..2.0_f32, -1.0..2.0_f32], opacity in -1.0..2.0_f32) {
        let [blue, green, red, alpha] = solid(color.map(Real::of), Real::of(opacity));
        prop_assert!(blue <= alpha && green <= alpha && red <= alpha);
    }

    #[test]
    fn a_full_opacity_cuts_the_fraction(color in [0..65280_u32, 0..65280_u32, 0..65280_u32, 0..65280_u32]) {
        prop_assert_eq!(faded(color, Real::ONE).map(u32::from), color.map(|value| value >> 8));
    }

    #[test]
    fn nothing_outside_leaves_the_drawn_pixel(drawn in any::<[u8; 4]>(), below in any::<[u8; 4]>()) {
        prop_assert_eq!(restored(drawn, below, Real::ZERO), drawn);
        prop_assert_eq!(restored(drawn, below, Real::ONE), below);
    }
}

proptest! {
    #[test]
    fn blends_leave_uncovered_pixels(color in any::<[u8; 4]>(), below in any::<[u8; 4]>()) {
        for blend in [Blend::Copy, Blend::Add, Blend::Max] {
            prop_assert_eq!(blended(blend, (color, 0), below), below);
        }
        prop_assert_eq!(blended(Blend::Min, (color, 0), below), below);
        prop_assert_eq!(blended(Blend::Copy, (color, 255), below), color);
    }
}
