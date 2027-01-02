use sake_geom::Size;
use proptest::prelude::*;

use crate::frame::{Frame, Plane};
use crate::hint::HintRect;
use crate::format::Number;

fn rect() -> impl Strategy<Value = HintRect> {
    (-4..10_i32, -4..10_i32, -2..10_i32, -2..10_i32).prop_map(|(x, y, width, height)| HintRect { x, y, width, height })
}

fn painted(size: (u32, u32), plane: Plane, frame: &mut Frame, first: u32) {
    for y in 0..size.1 {
        for (x, pixel) in frame.line_mut(plane, y).iter_mut().enumerate() {
            *pixel = first.saturating_add(y.saturating_mul(100)).saturating_add(u32::try_from(x).unwrap_or(u32::MAX));
        }
    }
}

/// 前の面の下の `high` 行。
fn rows_of(frame: &Frame, high: u32) -> Vec<Vec<u32>> {
    frame.strip(Plane::Front, 0..high, Vec::new()).rows().map(<[u32]>::to_vec).collect()
}

proptest! {
    #[test]
    fn only_the_hinted_pixels_move(size in (1..9_u32, 1..9_u32), rects in prop::collection::vec(rect(), 0..4)) {
        let format = Number::new(7).unwrap().format();
        let mut frame = Frame::new(format, Size { width: size.0, height: size.1 });
        painted(size, Plane::Front, &mut frame, 1000);
        painted(size, Plane::Back, &mut frame, 5000);
        let before = frame.clone();
        let rows = frame.present(&rects);
        let covered: Vec<_> = rects.iter().filter_map(|rect| rect.covered(size)).collect();
        prop_assert_eq!(rows.is_none(), covered.is_empty());
        for y in 0..size.1 {
            for (x, pixel) in (0..).zip(frame.line(Plane::Front, y)) {
                let inside = covered.iter().any(|covered| covered.columns.contains(&x) && covered.rows.contains(&y));
                let from = if inside { Plane::Back } else { Plane::Front };
                prop_assert_eq!(before.line(from, y).get(crate::number::index(x)), Some(pixel));
                if inside {
                    prop_assert!(rows.as_ref().is_some_and(|rows| rows.contains(&y)));
                }
            }
        }
        prop_assert_eq!(frame.pixels(Plane::Back), before.pixels(Plane::Back));
    }
}

proptest! {
    /// 据えた行は読み戻すと同じになり、足りない行は 0。
    #[test]
    fn seated_rows_read_back(size in (1..6_u32, 1..6_u32), words in prop::collection::vec(prop::collection::vec(any::<u32>(), 1..8), 0..6)) {
        let mut frame = Frame::new(Number::new(7).unwrap().format(), Size { width: size.0, height: size.1 });
        painted(size, Plane::Front, &mut frame, 1000);
        let before = rows_of(&frame, size.1);
        frame.seat(0..size.1, words.clone());
        let after = rows_of(&frame, size.1);
        for (y, line) in (0..).zip(&after) {
            for (x, pixel) in line.iter().enumerate() {
                let expected = match words.get(crate::number::index(y)) {
                    Some(row) => row.get(x).copied().or_else(|| before.get(crate::number::index(y)).and_then(|row| row.get(x)).copied()),
                    None => Some(0),
                };
                prop_assert_eq!(Some(*pixel), expected);
            }
        }
    }
}
