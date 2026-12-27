//! 円形グラデーションの性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Circle, PERIODIC_LIMIT, Radial, texels, whole};
use crate::color::Route;
use crate::brush::Look;
use crate::image::Area;
use crate::matrix::IDENTITY;
use crate::paint::Canvas;
use crate::ramp::{LONGEST, Mix, Ramp, Stop};
use crate::real::Real;

proptest! {
    #[test]
    fn a_flat_ellipse_is_one_colour(channels in [0..=1_u8, 0..=1_u8, 0..=1_u8], at in [0..32_u32, 0..32_u32], flat in 0..2_usize, extend in 0..3_u32) {
        let color = [channels[0], channels[1], channels[2], 1].map(|value| Real::from_int(i32::from(value)));
        let stops = [0, 1].map(|at| Stop { at: Real::from_int(at), color }).to_vec();
        let mut radius = [Real::of(8.0); 2];
        radius.get_mut(flat).into_iter().for_each(|value| *value = Real::ZERO);
        let radial = Radial { stops, mix: Mix::Encoded(Route::Same), extend, circle: Circle { center: [Real::of(16.0); 2], offset: [Real::ZERO; 2], radius } };
        let canvas = Canvas { pixels: [32; 2], area: Area::whole([32; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth: false };
        let ramp = Ramp::radial(radial, &Look::PLAIN, &canvas).map_err(|_| TestCaseError::fail("refused"))?;
        let [red, green, blue] = channels.map(|value| value.saturating_mul(255));
        prop_assert!(ramp.circular());
        prop_assert_eq!(ramp.at(Point { x: at[0], y: at[1] }), [blue, green, red, 255]);
    }

    #[test]
    fn the_table_length_is_a_power_of_two_that_holds_the_radius(bits in any::<u32>(), extend in 0..3_u32) {
        let length = Real::from_bits(bits);
        let size = texels(length, extend);
        prop_assert!(size.is_power_of_two() && size <= LONGEST);
        if Real::ZERO.at_most(length) && length.at_most(Real::of(1023.0)) {
            prop_assert!(length.floored().cast_unsigned() <= size);
        }
    }

    #[test]
    fn the_floor_stays_at_the_ends(bits in any::<u32>()) {
        let value = Real::from_bits(bits);
        let found = whole(value);
        if value.at_most(value) {
            prop_assert_eq!(found >= 0, Real::ZERO.at_most(value));
            prop_assert_eq!(found >= PERIODIC_LIMIT, Real::of(2_147_483_648.0).at_most(value));
        } else {
            prop_assert_eq!(found, 0);
        }
    }
}
