//! 一本の線の形の性質。

use sake_geom::FillRule;
use proptest::prelude::*;
use sake_geom::Size;
use sake_vector::real::Real;

use super::{Nib, cosmetic, figures, is_bezier, outlined, placed_nib, traced, polygon, reached, spent, stretches, stroke, stroke_to, under, wide, banded, capped};
use crate::paint::shape::{Cut, Quadrant, Shape};
use crate::paint::cover::Line;
use crate::matrix::Matrix;
use crate::Point;
use crate::paint::area::Reach;
use crate::paint::cover::Cover;

fn point((x, y): (i32, i32)) -> Point {
    Point { x: Real::from_int(x), y: Real::from_int(y) }
}

const HAIR: Nib = Nib { thickness: Real::ONE, width: Real::ONE, scales: false, opaque: true, widens: true };

proptest! {
    #[test]
    fn the_close_mark_keeps_the_kind(kind in 0u8..8, marks in 0u8..32) {
        prop_assert_eq!(is_bezier(kind | (marks << 3)), kind == 3);
    }

    #[test]
    fn a_closed_figure_traces_back_to_its_start(corners in proptest::collection::vec((-60i32..60, -60i32..60), 2..6)) {
        let count = corners.len();
        let kind = |index: usize| if index == 0 { 0 } else if index == count.wrapping_sub(1) { 0x81 } else { 1 };
        let nodes: Vec<_> = corners.iter().enumerate().map(|(index, &at)| (point(at), kind(index))).collect();
        let segments = traced(&nodes).unwrap_or_default();
        prop_assert_eq!(segments.len(), count);
        prop_assert_eq!(segments.last().map(|ends| ends[1]), corners.first().map(|&at| point(at)));
    }

    #[test]
    fn a_spent_segment_cuts_its_neighbours(corners in proptest::collection::vec((-60i32..60, -60i32..60), 3..6)) {
        let lines: Vec<[Point; 2]> = corners.windows(2).map(|pair| [point(pair[0]), point(pair[1])]).filter(|[from, to]| from != to).collect();
        prop_assume!(lines.len() > 1);
        let joint = lines.first().map(|[_, to]| [*to, *to]);
        let kept = spent(lines.iter().copied().take(1).chain(joint).chain(lines.iter().copied().skip(1)).collect());
        prop_assert_eq!(kept.iter().map(|(ends, _)| *ends).collect::<Vec<_>>(), lines.clone());
        prop_assert!(kept.first().is_some_and(|(_, cut)| cut.head.is_none()));
        prop_assert_eq!(kept.get(1).map(|(_, cut)| cut.head), kept.first().map(|(_, cut)| cut.tail));
        prop_assert!(spent(lines.clone()).iter().all(|(_, cut)| *cut == Cut::default()));
    }

    #[test]
    fn a_cut_end_covers_no_more(from in (16i32..600, 16i32..600), to in (16i32..600, 16i32..600)) {
        let size = Size { width: 48, height: 48 };
        let ends = [point(from), point(to)].map(|at| Point { x: at.x * Real::from_bits(0x3d80_0000), y: at.y * Real::from_bits(0x3d80_0000) });
        let nib = Nib { opaque: false, ..HAIR };
        let sum = |cut: Cut| match stroke_to(ends, nib, (Real::ONE, 4, cut), size) {
            Reach::Touches(Some(Cover::Shape(shape))) => (0..48).map(|y| shape.strip(Line { y, width: 48 }).counts.iter().sum::<u32>()).sum::<u32>(),
            Reach::Touches(None | Some(Cover::Trace(_) | Cover::Area(_))) | Reach::Outside | Reach::TooLarge => 0,
        };
        for quadrant in [Quadrant::LowerLeft, Quadrant::LowerRight] {
            let (cut, whole) = (sum(Cut { head: Some(quadrant), tail: Some(quadrant) }), sum(Cut::default()));
            prop_assert!(cut <= whole);
        }
        let swept = Shape::swept_to((from.0, from.1), (to.0, to.1), 4, Cut::default());
        prop_assert_eq!(swept.full(), 32);
    }

    #[test]
    fn the_identity_keeps_the_nib(thickness in 1i32..40, scales in any::<bool>()) {
        let thick = Real::from_int(thickness);
        let nib = Nib { thickness: thick, width: thick, scales, ..HAIR };
        let identity = Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO]);
        let placed = placed_nib(nib, &identity);
        prop_assert_eq!((placed.thickness, placed.width, placed.scales, placed.opaque, placed.widens), (thick, thick, scales, nib.opaque, nib.widens));
    }

    #[test]
    fn outlines_hold_one_shape_at_most(ends in proptest::collection::vec((-60i32..60, -60i32..60, -60i32..60, -60i32..60), 0..6), smoothing in 0u32..6, opaque in any::<bool>()) {
        let nib = Nib { opaque, ..HAIR };
        let size = Size { width: 64, height: 64 };
        let places = ends.iter().map(|&(x1, y1, x2, y2)| stroke([point((x1, y1)), point((x2, y2))], nib, (Real::ONE, smoothing), size));
        let shapes = outlined(places.collect()).iter().filter(|reach| matches!(reach, Reach::Touches(Some(Cover::Shape(_))))).count();
        prop_assert!(shapes <= 1);
    }

    #[test]
    fn a_line_without_length_paints_nothing(at in (-500i32..500, -500i32..500), thickness in 0i32..20, smoothing in 0u32..6) {
        let thick = Real::from_int(thickness);
        let nib = Nib { thickness: thick, width: thick, ..HAIR };
        prop_assert_eq!(stroke([point(at), point(at)], nib, (Real::ONE, smoothing), Size { width: 64, height: 64 }), Reach::Outside);
    }

    #[test]
    fn a_line_past_the_picture_paints_nothing(from in (100i32..500, 100i32..500), to in (100i32..500, 100i32..500), smoothing in 0u32..6) {
        prop_assert_eq!(stroke([point(from), point(to)], HAIR, (Real::ONE, smoothing), Size { width: 64, height: 64 }), Reach::Outside);
    }

    #[test]
    fn a_rough_opaque_hair_is_traced(from in (0i32..64, 0i32..64), to in (0i32..64, 0i32..64)) {
        prop_assume!(from != to);
        let reach = stroke([point(from), point(to)], HAIR, (Real::ONE, crate::paint::area::ROUGH), Size { width: 64, height: 64 });
        prop_assert!(matches!(reach, Reach::Touches(Some(Cover::Trace(_)))), "{reach:?}");
    }

    #[test]
    fn a_wide_pen_is_one_over_one_and_a_half(thickness in 0_i32..8) {
        let thickness = Real::from_int(thickness) * Real::HALF;
        prop_assert_eq!(wide(Nib { thickness, ..HAIR }), Real::of(1.5).below(thickness));
    }

    #[test]
    fn a_capped_line_adds_a_shape_for_each_head(from in (0i32..40, 0i32..40), to in (0i32..40, 0i32..40), heads in 0_usize..3) {
        let ends = [point(from), point(to)];
        let size = Size { width: 64, height: 64 };
        let nib = Nib { thickness: Real::from_int(3), width: Real::from_int(3), widens: true, ..HAIR };
        let triangle = [point((1, 1)), point((9, 1)), point((1, 9))];
        let reaches = capped(ends, ends, nib, (&vec![triangle; heads], crate::paint::area::ROUGH), size);
        let painted = matches!(stroke(ends, nib, (Real::ONE, crate::paint::area::ROUGH), size), Reach::Touches(Some(_)));
        prop_assert!(!painted || reaches.len() == heads.saturating_add(usize::from(from != to)), "{reaches:?}");
    }

    #[test]
    fn the_bands_reach_as_the_line_does(from in (0i32..40, 0i32..40), to in (0i32..40, 0i32..40), width in 2i32..12, smoothing in 0u32..6) {
        let ends = [point(from), point(to)];
        let size = Size { width: 64, height: 64 };
        let width = Real::from_int(width);
        let nib = Nib { thickness: width, width, widens: true, ..HAIR };
        let half = width * Real::HALF;
        let whole = stroke(ends, nib, (Real::ONE, smoothing), size);
        prop_assert_eq!(banded(ends, nib, (&[[half, half - width]], smoothing), size), whole);
    }

    #[test]
    fn the_reached_block_holds_both_ends(from in (-500i32..500, -500i32..500), to in (-500i32..500, -500i32..500)) {
        let block = reached([point(from), point(to)], HAIR, Real::ONE);
        for (x, y) in [from, to] {
            prop_assert!(block.left < x && x < block.right && block.top < y && y < block.bottom, "{block:?}");
        }
    }

    #[test]
    fn the_stretches_of_a_scale_are_its_factors(across in 1i32..100, down in 1i32..100) {
        let [a, d] = [across, down].map(Real::from_int);
        let by = Matrix::of([a, Real::ZERO, Real::ZERO, d, Real::ZERO, Real::ZERO]);
        prop_assert_eq!(stretches(&by), (a.smaller(d), a.larger(d)));
    }

    #[test]
    fn a_thin_line_under_an_even_scale_is_the_line_of_the_moved_ends(from in (0i32..30, 0i32..30), to in (0i32..30, 0i32..30), smoothing in 0u32..6) {
        let ends = [point(from), point(to)];
        let same = Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO]);
        let size = Size { width: 64, height: 64 };
        let (place, block) = under(ends, HAIR, &same, (Real::ONE, smoothing), size);
        prop_assert_eq!(place, stroke(ends, HAIR, (Real::ONE, smoothing), size));
        prop_assert_eq!(block, reached(ends, HAIR, Real::ONE));
    }

    #[test]
    fn a_polygon_of_fewer_than_three_corners_paints_nothing(at in (0i32..30, 0i32..30), to in (0i32..30, 0i32..30), rule in prop::sample::select(&FillRule::EACH), smoothing in 0u32..6) {
        prop_assert_eq!(polygon(&[point(at), point(to)], rule, smoothing), Some(Reach::Outside));
        prop_assert_eq!(polygon(&[point(at)], rule, smoothing), Some(Reach::Outside));
    }

    #[test]
    fn a_curve_far_from_the_picture_is_refused(far in 20_000_000i32..30_000_000, smoothing in 0u32..6) {
        prop_assert_eq!(figures(&[(point((far, 0)), 0), (point((0, 0)), 3), (point((0, 1)), 3), (point((1, 1)), 3)], FillRule::Winding, smoothing), None);
    }

    #[test]
    fn a_figure_has_no_zero_pixel_pen(thickness in 0i32..4, scales: bool) {
        let nib = Nib { thickness: Real::from_int(thickness), scales, ..HAIR };
        let figure = nib.for_figure();
        let widened = thickness == 0 && !scales;
        let expected = if widened { (Real::ONE, Real::ONE) } else { (nib.thickness, nib.width) };
        let same = figure.thickness.equals(expected.0) && figure.width.equals(expected.1);
        prop_assert!(same);
    }

    #[test]
    fn a_thin_pen_is_cosmetic_under_the_identity(thickness in 0i32..10) {
        let same = Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO]);
        let nib = Nib { thickness: Real::from_int(thickness), ..HAIR };
        prop_assert_eq!(cosmetic(nib, &same), thickness <= 1);
    }
}
