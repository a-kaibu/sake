//! 点線の位置の性質。

use proptest::prelude::*;

use super::{Dot, Ruler, phase};
use crate::chord::{Course, Cycle, Edge, edges};
use crate::figure::Outline;
use crate::matrix::IDENTITY;
use crate::real::Real;
use crate::real::Double;

/// 整数 `value` の倍精度の数。
fn whole(value: i32) -> Double {
    Double::of(Real::from_int(value))
}

proptest! {
    #[test]
    fn a_phase_lies_in_the_period(period in 1..200_i32, offset in -2000..2000_i32) {
        let found = phase(whole(period), whole(offset));
        prop_assert!(found.is_ok_and(|at| whole(0).at_most(at) && at.below(whole(period))));
    }

    #[test]
    fn a_period_that_does_not_advance_is_refused(period in -200..=0_i32, offset in -2000..2000_i32) {
        prop_assert!(phase(whole(period), whole(offset)).is_err());
    }
}

/// 幅 `width`、高さ `height` の長方形の輪郭の、点と間 `lengths` の一回りを持つ線。
fn sides(width: i32, height: i32, cycle: Cycle) -> Vec<Edge> {
    let outline = Outline::rectangle([0, 0, width, height].map(Real::from_int));
    outline.contours.iter().flat_map(|contour| edges(contour, Course::Rectangle, IDENTITY, cycle).unwrap_or_default()).collect()
}

proptest! {
    #[test]
    fn spans_stay_on_the_outline_in_order(width in 1..40_i32, height in 1..40_i32, dash in 1..20_i32, gap in 1..20_i32) {
        let cycle = Cycle { phase: Double::ZERO, period: whole(dash.saturating_add(gap)), scale: Double::ONE };
        let found = sides(width, height, cycle);
        let length = whole(width.saturating_add(height).saturating_mul(2));
        let spans = Ruler { edges: &found, cycle, closed: true }.spans(&[whole(dash), whole(gap)]);
        let spans = spans.map_err(|_| TestCaseError::fail("refused"))?;
        prop_assert!(!spans.is_empty());
        let mut before = whole(0);
        for span in &spans {
            prop_assert!(before.at_most(span.from) && span.from.at_most(span.to) && span.to.at_most(length));
            before = span.from;
        }
    }

    #[test]
    fn a_dot_is_the_same_length_from_both_ends_of_a_turn(width in 1..40_i32, turn in 1..5_i32, phase in 0..20_i32, period in 1..40_i32) {
        let cycle = Cycle { phase: Double::ZERO, period: whole(period), scale: Double::ONE };
        let dot = Dot { turn: whole(turn), phase: whole(phase), period: whole(period) };
        for edge in sides(width, width, cycle) {
            let [after, before] = dot.distances(&edge);
            prop_assert!(whole(0).at_most(after) && whole(0).at_most(before));
            prop_assert!(after.equals(before));
        }
    }
}
