//! 塗りつぶしの性質。

use proptest::prelude::*;
use sake_geom::{Point, Size};

use super::reached;

/// 1 から 12 画素四方の面の、塗れる画素と始めの点。
fn surfaces() -> impl Strategy<Value = (Vec<bool>, Size<usize>, Point<usize>)> {
    (1usize..=12, 1usize..=12).prop_flat_map(|(width, height)| {
        (proptest::collection::vec(prop::bool::weighted(0.65), width.saturating_mul(height)), 0..width, 0..height)
            .prop_map(move |(open, x, y)| (open, Size { width, height }, Point { x, y }))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_reached_cells_are_exactly_the_connected_open_ones((open, size, start) in surfaces()) {
        let mut marked = vec![false; open.len()];
        for (y, spans) in reached(&open, size, start) {
            let mut after = i64::MIN;
            for (left, right) in spans {
                prop_assert!(after < left && left < right);
                after = right;
                for x in left..right {
                    let at = usize::try_from(y).expect("行").strict_mul(size.width).strict_add(usize::try_from(x).expect("列"));
                    marked[at] = true;
                }
            }
        }
        // 始めが塗れれば始めを含み、隣へ広げて増える分が無くなるまで広げたもの。
        let mut grown = vec![false; open.len()];
        let first = start.y.strict_mul(size.width).strict_add(start.x);
        grown[first] = open[first];
        for _ in 0..open.len() {
            for at in 0..open.len() {
                let (x, y) = (at.strict_rem(size.width), at.strict_div(size.width));
                let beside = [
                    (x > 0).then(|| at.strict_sub(1)),
                    (x.strict_add(1) < size.width).then(|| at.strict_add(1)),
                    (y > 0).then(|| at.strict_sub(size.width)),
                    (y.strict_add(1) < size.height).then(|| at.strict_add(size.width)),
                ];
                grown[at] |= open[at] && beside.into_iter().flatten().any(|next| grown[next]);
            }
        }
        prop_assert_eq!(marked, grown);
    }
}
