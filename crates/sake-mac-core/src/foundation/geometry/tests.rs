//! 矩形の計算の試験。

use proptest::prelude::*;

use super::{Edge, contains, divide, equal_sizes, intersects};
use crate::appkit::screen::Frame;

/// 実機の記録の矩形の行。
const RECORD: &str = include_str!("../../../../../guest/mac/golden/appkit-constants.stdout");

const fn frame([x, y, width, height]: [f64; 4]) -> Frame {
    Frame { x, y, width, height }
}

/// 記録の源の、同じ順の矩形、点、切り取る量。
const RECTS: [[f64; 4]; 11] = [
    [0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0], [10.0, 0.0, 5.0, 5.0], [2.0, 2.0, 3.0, 3.0], [0.0, 0.0, 0.0, 10.0],
    [0.0, 0.0, -4.0, 10.0], [-5.0, -5.0, 5.0, 5.0], [0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0], [9.5, 9.5, 1.0, 1.0],
    [10.0, 10.0, -5.0, -5.0],
];
const POINTS: [[f64; 2]; 9] = [[0.0, 0.0], [10.0, 10.0], [10.0, 5.0], [5.0, 10.0], [9.999, 9.999], [-1.0, 5.0], [5.0, 5.0], [0.0, 5.0], [-2.0, 5.0]];
const AMOUNTS: [f64; 5] = [0.0, 3.0, 10.0, 12.0, -1.0];

fn written(rect: Frame) -> String {
    format!("{{{} {} {} {}}}", rect.x, rect.y, rect.width, rect.height)
}

#[test]
fn answers_as_recorded() {
    let mut expected = String::new();
    for (a, first) in RECTS.into_iter().map(frame).enumerate() {
        for (b, second) in RECTS.into_iter().map(frame).enumerate() {
            let sizes = equal_sizes([first.width, first.height], [second.width, second.height]);
            expected.push_str(&format!("pair {a} {b} {} {} {}\n", u8::from(first == second), u8::from(intersects(first, second)), u8::from(sizes)));
        }
        for (p, point) in POINTS.into_iter().enumerate() {
            expected.push_str(&format!("inside {a} {p} {}\n", u8::from(contains(first, point))));
        }
        for (amount, cut) in AMOUNTS.into_iter().enumerate() {
            for value in 0..4 {
                let [slice, rest] = divide(first, cut, Edge::from_value(value).unwrap());
                expected.push_str(&format!("divide {a} {amount} {value} {} {}\n", written(slice), written(rest)));
            }
        }
    }
    assert_eq!(RECORD.find("pair 0 0").and_then(|at| RECORD.get(at..)), Some(expected.as_str()));
    assert_eq!(Edge::from_value(4), None);
}

/// 整数の角の矩形。
fn whole() -> impl Strategy<Value = Frame> {
    (-6_i8..6, -6_i8..6, 0_i8..6, 0_i8..6).prop_map(|(x, y, width, height)| frame([x, y, width, height].map(f64::from)))
}

/// 一辺 1 の升目の中心。矩形の角が整数なので、面積の数え方になる。
fn cells() -> impl Iterator<Item = [f64; 2]> {
    (-14_i8..14).flat_map(|x| (-14_i8..14).map(move |y| [f64::from(x) + 0.5, f64::from(y) + 0.5]))
}

proptest! {
    #[test]
    fn intersecting_rects_share_a_cell(a in whole(), b in whole()) {
        prop_assert_eq!(intersects(a, b), cells().any(|cell| contains(a, cell) && contains(b, cell)));
    }

    #[test]
    fn the_parts_cover_the_rect_once(rect in whole(), amount in 0_i8..8, value in 0_u64..4) {
        let [slice, rest] = divide(rect, f64::from(amount), Edge::from_value(value).unwrap());
        for cell in cells() {
            let holding = [slice, rest].into_iter().filter(|part| contains(*part, cell)).count();
            prop_assert_eq!(holding, usize::from(contains(rect, cell)));
        }
    }

    #[test]
    fn sizes_are_equal_as_pairs(a in [0_i8..3, 0_i8..3], b in [0_i8..3, 0_i8..3]) {
        prop_assert_eq!(equal_sizes(a.map(f64::from), b.map(f64::from)), a == b);
    }
}
