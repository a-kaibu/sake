use super::{Parallelogram, Pick, Shape};
use proptest::prelude::*;
use sake_geom::{Point, Size};

fn at(x: i64, y: i64) -> Point<i64> {
    Point { x, y }
}

/// 上左 `origin`、横の辺 `right`、縦の辺 `down` の平行四辺形。
fn spread(origin: Point<i64>, right: (i64, i64), down: (i64, i64), source: (i64, i64)) -> Option<Parallelogram> {
    let corners = [origin, at(origin.x.saturating_add(right.0), origin.y.saturating_add(right.1)), at(origin.x.saturating_add(down.0), origin.y.saturating_add(down.1))];
    match Parallelogram::shape(corners, Size { width: source.0, height: source.1 }) {
        Some(Shape::Spread(shape)) => Some(shape),
        Some(Shape::Flat) | None => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_upright_rectangle_magnifies_by_whole_factors(ox in -50i64..50, oy in -50i64..50, sw in 1i64..9, sh in 1i64..9, kx in 1i64..4, ky in 1i64..4, x in -5i64..40, y in -5i64..40) {
        let shape = spread(at(ox, oy), (sw.saturating_mul(kx), 0), (0, sh.saturating_mul(ky)), (sw, sh)).unwrap();
        let pick = shape.pick(at(ox.saturating_add(x), oy.saturating_add(y)));
        let inside = (0..sw.saturating_mul(kx)).contains(&x) && (0..sh.saturating_mul(ky)).contains(&y);
        let expected = if inside { Pick::Source(usize::try_from(y.checked_div(ky).unwrap().saturating_mul(sw).saturating_add(x.checked_div(kx).unwrap())).unwrap()) } else { Pick::Outside };
        prop_assert_eq!(pick, Some(expected));
    }

    #[test]
    fn every_picked_pixel_is_in_the_bounds_and_the_source(right in (-20i64..20, -20i64..20), down in (-20i64..20, -20i64..20), sw in 1i64..9, sh in 1i64..9, x in -60i64..60, y in -60i64..60) {
        let Some(shape) = spread(at(0, 0), right, down, (sw, sh)) else { return Ok(()) };
        let bounds = shape.bounds().unwrap();
        if let Some(Pick::Source(index)) = shape.pick(at(x, y)) {
            prop_assert!(index < usize::try_from(sw.saturating_mul(sh)).unwrap());
            prop_assert!(x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom);
        }
    }

    #[test]
    fn points_on_one_line_are_flat(step in (-20i64..20, -20i64..20), k in -3i64..4, sw in 1i64..9, sh in 1i64..9) {
        let corners = [at(1, 2), at(1i64.saturating_add(step.0), 2i64.saturating_add(step.1)), at(1i64.saturating_add(step.0.saturating_mul(k)), 2i64.saturating_add(step.1.saturating_mul(k)))];
        prop_assert_eq!(Parallelogram::shape(corners, Size { width: sw, height: sh }), Some(Shape::Flat));
    }
}

#[test]
fn coefficients_that_do_not_fit_are_refused() {
    assert_eq!(Parallelogram::shape([at(0, 0), at(i64::MAX, 0), at(0, 2)], Size { width: 2, height: 2 }), None);
}
