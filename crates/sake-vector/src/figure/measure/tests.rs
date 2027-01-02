use proptest::prelude::*;

use super::{area, length};
use crate::figure::Outline;
use crate::figure::fence::Figure;
use crate::matrix::IDENTITY;
use crate::real::Real;

fn real(value: i16) -> Real {
    Real::of(f32::from(value))
}

proptest! {
    /// 整数の辺の長方形は、整数で数えた面積と周の長さになる。
    #[test]
    fn rectangles_match_whole_numbers(edges in [-200i16..200, -200i16..200, -200i16..200, -200i16..200], across in -4i16..5, down in -4i16..5) {
        let [left, top, right, bottom] = edges;
        let figure = Figure::of(Outline::rectangle(edges.map(real)));
        let world = [real(across), Real::ZERO, Real::ZERO, real(down), real(3), real(-7)];
        let side = |from: i16, to: i16, by: i16| f32::from(to.saturating_sub(from).saturating_abs().saturating_mul(by.saturating_abs()));
        let (wide, high) = (side(left, right, across), side(top, bottom, down));
        prop_assert_eq!(area(&figure, world).map(Real::bits), Some((wide * high).to_bits()));
        prop_assert_eq!(length(&figure, world).map(Real::bits), Some((2.0 * (wide + high)).to_bits()));
    }

    /// 楕円は面積も長さも答えない。
    #[test]
    fn curves_are_refused(radius in 1i16..100) {
        let figure = Figure::of(Outline::ellipse([real(0), real(0), real(radius), real(radius)]));
        prop_assert_eq!(area(&figure, IDENTITY), None);
        prop_assert_eq!(length(&figure, IDENTITY), None);
    }
}
