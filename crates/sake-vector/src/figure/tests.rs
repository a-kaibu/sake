//! 決まった形の輪郭の性質。

use sake_geom::FillRule;
use proptest::prelude::*;

use super::{Outline, Piece};
use crate::matrix::IDENTITY;
use crate::real::Real;

/// 小さい整数の数。
fn small() -> impl Strategy<Value = Real> {
    (-64..64_i32).prop_map(Real::from_int)
}

/// 四つの縁。
fn edges() -> impl Strategy<Value = [Real; 4]> {
    [small(), small(), small(), small()]
}

proptest! {
    #[test]
    fn rectangles_make_one_contour_each(rects in prop::collection::vec(edges(), 0..5)) {
        let outline = Outline::rectangles(&rects);
        prop_assert_eq!(outline.rule, FillRule::Winding);
        prop_assert_eq!(outline.contours.len(), rects.len());
        prop_assert!(outline.contours.iter().all(|contour| contour.closed && contour.pieces.len() == 3));
    }

    #[test]
    fn a_segment_is_one_open_line(from in [small(), small()], to in [small(), small()]) {
        let outline = Outline::segment(from, to);
        prop_assert_eq!(outline.contours.len(), 1);
        prop_assert!(outline.contours.iter().all(|contour| !contour.closed && contour.start == from && contour.pieces == [Piece::Line(to)]));
    }

    #[test]
    fn a_rectangle_starts_at_its_left_top(rect in edges()) {
        let [left, top, _, _] = rect;
        let outline = Outline::rectangle(rect);
        prop_assert_eq!(outline.contours.first().map(|contour| contour.start), Some([left, top]));
    }

    #[test]
    fn an_ellipse_is_closed_and_returns_to_its_start(center in [small(), small()], radii in [1..64_i32, 1..64_i32]) {
        let [across, down] = radii.map(Real::from_int);
        let [x, y] = center;
        let outline = Outline::ellipse([x, y, across, down]);
        let contour = outline.contours.first();
        prop_assert!(contour.is_some_and(|contour| contour.closed));
        prop_assert_eq!(contour.and_then(|contour| contour.pieces.last().map(Piece::last)), contour.map(|contour| contour.start));
    }

    #[test]
    fn the_identity_keeps_the_points(rect in edges()) {
        let outline = Outline::rectangle(rect);
        prop_assert_eq!(outline.through(IDENTITY).contours, outline.contours);
    }

    #[test]
    fn a_pull_adds_one_piece_ending_at_the_target(from in [small(), small()], pull in [small(), small()], end in [small(), small()]) {
        let mut outline = Outline::empty();
        outline.begin(from, true);
        outline.pull([pull, end]);
        let found: Vec<_> = outline.contours.iter().flat_map(|contour| contour.pieces.iter().map(Piece::last)).collect();
        prop_assert_eq!(found, vec![end]);
    }
}

proptest! {
    #[test]
    fn a_traced_rectangle_is_one_polygon(width in 1..40_i32, height in 1..40_i32, smooth in any::<bool>()) {
        let outline = super::Outline::rectangle([0, 0, width, height].map(crate::real::Real::from_int));
        let found = super::Figure::traced(outline.contours, smooth, [64, 64]);
        let found = found.map_err(|_| TestCaseError::fail("refused"))?;
        prop_assert_eq!(found.len(), 1);
        prop_assert!(found.iter().all(|polygon| polygon.len() >= 4));
    }
}
