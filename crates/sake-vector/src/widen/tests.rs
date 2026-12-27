//! 線の輪郭を作る計算の性質。

use proptest::prelude::*;

use super::{Look, short, stations, tangents, tiny, widened};
use crate::figure::Outline;
use crate::matrix::IDENTITY;
use crate::pen::{Pen, Way};
use crate::rail::{Join, Rails};
use crate::real::{Double, Real};

/// 整数の点。
fn point() -> impl Strategy<Value = Way> {
    [-64..64_i32, -64..64_i32].prop_map(|[x, y]| Way { x: Double::of(Real::from_int(x)), y: Double::of(Real::from_int(y)) })
}

proptest! {
    #[test]
    fn only_drawn_rails_stretch_their_ends(from in point(), to in point(), by in point()) {
        prop_assume!(from != to);
        let Ok(Some(pen)) = Pen::new(IDENTITY, Real::from_int(3)) else { return Err(TestCaseError::fail("pen")) };
        let mut rails = Rails::new(&pen, from, pen.aim(to - from));
        let still = [rails.square_start(by), rails.square_end(by)];
        prop_assert_eq!(still, [false, false]);
        rails.straight(&pen, to);
        let (starts, ends) = (rails.starts(), rails.ends());
        let moved = [rails.square_start(by), rails.square_end(by)];
        prop_assert_eq!(moved, [true, true]);
        prop_assert_eq!(rails.starts(), starts.map(|way| way + by));
        prop_assert_eq!(rails.ends(), ends.map(|way| way + by));
    }

    #[test]
    fn a_point_is_short_and_tiny_only_at_the_start(from in point(), to in point()) {
        prop_assert_eq!(short(from, to), from == to);
        prop_assert_eq!(tiny(from, [from, to, from]), from == to);
    }

    #[test]
    fn a_skipped_corner_stays_round_or_bevels_nothing(skipped in any::<bool>()) {
        prop_assert_eq!(Look::after(Join::Round, skipped), Join::Round);
        prop_assert_eq!(Look::after(Join::Bevel, skipped), if skipped { Join::Miter(Double::ONE) } else { Join::Bevel });
    }

    #[test]
    fn tangents_point_away_from_the_ends(from in point(), to in point()) {
        let [start, end] = tangents(from, [from, to, to]);
        let across = to - from;
        prop_assert_eq!([start, end], [across, across]);
    }

    #[test]
    fn stations_finish_at_the_end_point(from in point(), first in point(), to in point(), end in point()) {
        let found = stations(from, [first, first, to], end);
        prop_assert_eq!(found.last().copied(), Some((to, end, true)));
    }

    #[test]
    fn a_thin_rectangle_line_has_an_outline(sides in [1..64_i32, 1..64_i32], width in 1..8_i32) {
        let [across, down] = sides.map(Real::from_int);
        let outline = Outline::rectangle([Real::ZERO, Real::ZERO, across, down]);
        let found = widened(&outline, IDENTITY, Real::from_int(width), Look::PLAIN);
        prop_assert!(found.is_ok_and(|contours| !contours.is_empty()));
    }
}
