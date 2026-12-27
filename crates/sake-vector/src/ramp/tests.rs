//! グラデーションの色の性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::{Gradient, Mix, Ramp, Stop};
use crate::color::Route;
use crate::brush::Look;
use crate::image::Area;
use crate::matrix::IDENTITY;
use crate::paint::Canvas;
use crate::real::Real;

proptest! {
    #[test]
    fn a_gradient_of_one_colour_is_that_colour(channels in [0..=1_u8, 0..=1_u8, 0..=1_u8], at in [0..32_u32, 0..32_u32], far in 1..32_i32) {
        let color = [channels[0], channels[1], channels[2], 1].map(|value| Real::from_int(i32::from(value)));
        let stops = [0, 1].map(|at| Stop { at: Real::from_int(at), color }).to_vec();
        let gradient = Gradient { stops, mix: Mix::Encoded(Route::Same), extend: 0, start: [Real::ZERO; 2], end: [Real::from_int(far), Real::ZERO] };
        let canvas = Canvas { pixels: [32; 2], area: Area::whole([32; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth: false };
        let ramp = Ramp::spread(gradient, &Look::PLAIN, &canvas).map_err(|_| TestCaseError::fail("refused"))?;
        let found = ramp.unrounded(Point { x: at[0], y: at[1] });
        let [red, green, blue] = channels.map(|value| u32::from(value).saturating_mul(255 * 256));
        prop_assert_eq!(found, [blue, green, red, 255 * 256]);
    }
}
