//! 線のグラデーションの色の表の性質。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::Ramp;
use crate::blend::Blend;
use crate::line::Line;
use crate::matrix::Matrix;

fn brush(colors: [u32; 2], width: u16, wrap: u32) -> Line {
    let side = Real::from_int(i32::from(width));
    let identity = Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO]);
    Line { rect: [Real::ZERO, Real::ZERO, side, side], matrix: identity, colors, gamma: 0, wrap, blend: Blend::One(Real::ONE) }
}

proptest! {
    #[test]
    fn a_line_of_one_colour_stays_that_colour(color in any::<u32>(), width in 1u16..600, wrap in 0u32..5, y in any::<u32>(), start in 0u32..10_000) {
        let color = color | 0xff00_0000;
        let ramp = Ramp::of(&brush([color, color], width, wrap), Real::ONE).unwrap();
        let painted = ramp.line(y, start..start.saturating_add(64));
        prop_assert_eq!(painted.len(), 64);
        for pixel in painted {
            for (got, wanted) in pixel.to_le_bytes().into_iter().zip(color.to_le_bytes()) {
                prop_assert!(got.abs_diff(wanted) <= 1, "{pixel:#010x} {color:#010x}");
            }
        }
    }

    #[test]
    fn opaque_ends_paint_opaque_pixels(colors in any::<[u32; 2]>(), width in 1u16..600, wrap in 0u32..5, y in any::<u32>(), start in any::<u32>()) {
        let ramp = Ramp::of(&brush(colors.map(|color| color | 0xff00_0000), width, wrap), Real::ONE).unwrap();
        for pixel in ramp.line(y, start..start.saturating_add(32)) {
            prop_assert_eq!(pixel >> 24, 255);
        }
    }
}
