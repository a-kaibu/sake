use proptest::prelude::*;

use super::{NOTHING, extent};
use crate::figure::fence::Figure;
use crate::figure::{Contour, Outline, Piece};
use crate::matrix::{IDENTITY, Matrix};
use crate::real::Real;

fn real() -> impl Strategy<Value = Real> {
    (-1000i16..1000).prop_map(|value| Real::of(f32::from(value) / 8.0))
}

fn point() -> impl Strategy<Value = [Real; 2]> {
    [real(), real()]
}

/// 曲線を細かく刻んだ点 (倍精度の別の計算)。
fn sampled(points: [[Real; 2]; 4]) -> Vec<[f64; 2]> {
    let at = |axis: usize, t: f64| {
        let [a, b, c, d] = points.map(|point| f64::from(f32::from_bits(point[axis].bits())));
        let u = 1.0 - t;
        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
    };
    (0..=64).map(|step| f64::from(step) / 64.0).map(|t| [at(0, t), at(1, t)]).collect()
}

fn one(points: [[Real; 2]; 4], matrix: Matrix) -> (Figure, Matrix) {
    let [start, first, second, to] = points;
    let contour = Contour { start, pieces: vec![Piece::Curve([first, second, to])], marks: Vec::new(), closed: false, filled: true };
    (Figure::of(Outline { contours: vec![contour], ..Outline::empty() }), matrix)
}

proptest! {
    #[test]
    fn answered_curves_stay_inside(points in [point(), point(), point(), point()]) {
        let (figure, world) = one(points, IDENTITY);
        if let Some(edges) = extent(&figure, world) {
            let [left, top, right, bottom] = edges.map(|edge| f64::from(f32::from_bits(edge.bits())));
            let slack = 1e-9;
            for [x, y] in sampled(points) {
                prop_assert!(x >= left - slack && x <= right + slack && y >= top - slack && y <= bottom + slack);
            }
        }
    }

    #[test]
    fn hollow_figures_do_not_count(start in point()) {
        let contour = Contour { start, pieces: Vec::new(), marks: Vec::new(), closed: false, filled: false };
        let figure = Figure::of(Outline { contours: vec![contour], ..Outline::empty() });
        prop_assert_eq!(extent(&figure, IDENTITY), Some(NOTHING));
    }
}
