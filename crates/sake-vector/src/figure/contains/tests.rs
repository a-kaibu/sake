use proptest::prelude::*;

use super::contains;
use crate::figure::Outline;
use crate::figure::fence::Figure;
use crate::matrix::IDENTITY;
use crate::real::Real;

fn real(eighths: i16) -> Real {
    Real::of(f32::from(eighths) / 8.0)
}

proptest! {
    /// 長方形は、点から長方形までの距離が許容値より小さいときに限り中。
    #[test]
    fn rectangles_answer_by_distance(edges in [-80i16..80, -80i16..80, -80i16..80, -80i16..80], at in [-100i16..100, -100i16..100], tolerance in 1i16..40) {
        let [left, top, right, bottom] = edges;
        let (low, high) = ([left.min(right), top.min(bottom)], [left.max(right), top.max(bottom)]);
        let gap = |axis: usize| f64::from(i16::max(low[axis].saturating_sub(at[axis]), at[axis].saturating_sub(high[axis])).max(0)) / 8.0;
        let away = libm::hypot(gap(0), gap(1));
        let reach = f64::from(tolerance) / 8.0;
        let figure = Figure::of(Outline::rectangle([real(left), real(top), real(right), real(bottom)]));
        let got = contains(&figure, IDENTITY, [real(at[0]), real(at[1])], real(tolerance));
        if (away - reach).abs() > 0.01 {
            prop_assert_eq!(got, Some(away < reach));
        }
    }

    /// 楕円は、答えるなら式の内外と合う。
    #[test]
    fn ellipses_agree_with_their_equation(at in [-100i16..100, -100i16..100]) {
        let figure = Figure::of(Outline::ellipse([real(0), real(0), real(64), real(32)]));
        if let Some(inside) = contains(&figure, IDENTITY, [real(at[0]), real(at[1])], real(1)) {
            let [across, down] = [f64::from(at[0]) / 64.0, f64::from(at[1]) / 32.0];
            let value = across * across + down * down;
            if value < 0.99 {
                prop_assert!(inside);
            } else if value > 1.2 {
                prop_assert!(!inside);
            }
        }
    }
}
