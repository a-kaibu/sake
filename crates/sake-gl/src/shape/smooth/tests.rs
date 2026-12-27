//! 決まった入力と性質で確かめる。

use super::{BIAS, Level, Place, biased, by_row, covered_index, patches, single, unbiased};
use crate::frame::Bounds;
use crate::state::Area;

const AREA: Area = Area { x: 0, y: 0, width: 8, height: 8 };

fn at(x: f32, y: f32) -> Place {
    Place { x: BIAS + x, y: BIAS + y }
}

#[test]
fn places_are_biased() {
    assert_eq!(Place::new([0.0, 0.0, 0.0, 1.0], AREA, 8), at(4.0, 4.0));
    assert_eq!(Place::new([2.0, 2.0, 0.0, 2.0], AREA, 10), at(8.0 - 1.0 / 256.0, 2.0 + 1.0 / 256.0));
    assert_eq!(at(-1.0, 8.0).inside(AREA, 8), at(0.0, 8.0 - 1.0 / 256.0));
    assert_eq!((unbiased(40_963), unbiased(5), biased(1..3), single(-3), super::cut(-2.5)), (Some(3), None, 40_961..40_963, -3.0, -2));
}

#[test]
fn corners_are_sorted_by_row() {
    let sorted = |[a, b, c]: [f32; 3]| by_row([(0, at(0.0, a)), (1, at(0.0, b)), (2, at(0.0, c))]).map(|(corner, _)| corner);
    assert_eq!([sorted([0.0, 1.0, 2.0]), sorted([0.0, 2.0, 1.0]), sorted([1.0, 2.0, 0.0])], [[0, 1, 2], [0, 2, 1], [2, 0, 1]]);
    assert_eq!([sorted([1.0, 0.0, 2.0]), sorted([2.0, 0.0, 1.0]), sorted([2.0, 1.0, 0.0])], [[1, 0, 2], [1, 2, 0], [2, 1, 0]]);
}

#[test]
fn samples_inside_are_counted() {
    let whole = Bounds { left: 0, right: 8, bottom: 0, top: 8 };
    let mut seen = Vec::new();
    patches([at(0.0, 0.0), at(2.0, 0.0), at(0.0, 2.0)], 4, whole, |patch| seen.push((patch.x, patch.down, patch.cover)));
    assert_eq!(seen.iter().map(|(x, down, _)| (*x, *down)).collect::<Vec<_>>(), [(0, 0), (1, 0), (0, 1)]);
    assert_eq!(seen.first(), Some(&(0, 0, 1.0)));
    // 斜めの辺の画素は、辺の上の標本の分だけ半分より多いか少ない。
    assert!(seen.iter().skip(1).all(|(_, _, cover)| [6.0 / 16.0, 10.0 / 16.0].contains(cover)));
    let mut none = 0;
    patches([at(0.0, 0.0), at(2.0, 0.0), at(4.0, 0.05)], 8, whole, |_| none += 1);
    patches([at(0.0, 0.0), at(2.0, 0.0), at(0.0, 2.0)], 8, Bounds { left: 3, ..whole }, |_| none += 1);
    assert_eq!(none, 0);
}

#[test]
fn levels_pass_through_the_corners() {
    let level = Level::new([at(0.0, 0.0), at(4.0, 0.0), at(0.0, 4.0)], [0.0, 64.0, 128.0]);
    assert_eq!([level.at([BIAS, BIAS]), level.at([BIAS + 2.0, BIAS + 1.0])], [0.0, 64.0]);
}

#[test]
fn covers_go_into_the_low_bits_of_the_index() {
    assert_eq!([covered_index(200.0, 0.5), covered_index(17.5, 1.0)], [200.0, 31.0]);
}
