//! 線を置き方にする性質。

use sake_geom::FillRule;
use proptest::prelude::*;

use crate::figure::{Figure, Outline};
use crate::matrix::IDENTITY;
use crate::paint::Canvas;
use crate::real::Real;

/// 64 画素四方の描画先。
fn canvas(smooth: bool) -> Canvas {
    Canvas { pixels: [64, 64], area: sake_geom::Rect::whole([64, 64].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth }
}

proptest! {
    #[test]
    fn a_line_inside_is_painted(origin in [8..24_i32, 8..24_i32], sides in [8..24_i32, 8..24_i32], width in 1..4_i32, smooth in any::<bool>()) {
        let ([left, top], [across, down]) = (origin, sides);
        let rect = [left, top, left.strict_add(across), top.strict_add(down)].map(Real::from_int);
        let width = Real::from_int(width);
        let framed = canvas(smooth).framed(rect, width, FillRule::Alternate);
        prop_assert!(framed.is_ok_and(|placed| !placed.is_empty()));
        let lined = canvas(smooth).lined(&Figure::of(Outline::rectangle(rect)), width, None);
        prop_assert!(lined.is_ok_and(|placed| !placed.is_empty()));
    }

    #[test]
    fn a_width_that_is_not_a_number_paints_nothing(smooth in any::<bool>()) {
        let figure = Figure::of(Outline::rectangle([Real::ZERO, Real::ZERO, Real::ONE, Real::ONE]));
        let found = canvas(smooth).lined(&figure, Real::of(f32::NAN), None);
        prop_assert!(found.is_ok_and(|placed| placed.is_empty()));
    }
}
