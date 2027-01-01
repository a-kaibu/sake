//! 実機で測った並び。

use proptest::prelude::*;

use super::{Shape, Source, before, order};
use crate::Size;

/// 辺 `side`、深さ `bits` の DIB。
fn dib(side: u32, bits: u32) -> Shape {
    Shape { size: Size { width: side, height: side }, source: Source::Dib(bits) }
}

/// 辺 `side` の PNG。
fn png(side: u32) -> Shape {
    Shape { size: Size { width: side, height: side }, source: Source::Png }
}

/// 32 ビットの DIB の、辺の並びの返る順の辺。
fn sides(listed: &[u32]) -> Vec<u32> {
    let shapes: Vec<Shape> = listed.iter().map(|&side| dib(side, 32)).collect();
    order(&shapes).unwrap().into_iter().map(|at| listed[at]).collect()
}

#[test]
fn pairs_are_ordered_as_windows() {
    let cases = [
        ([dib(3, 32), dib(4, 32)], [1, 0]),
        ([dib(4, 32), dib(3, 32)], [1, 0]),
        ([dib(32, 32), dib(4, 32)], [0, 1]),
        ([dib(9, 8), dib(3, 32)], [1, 0]),
        ([dib(3, 32), dib(9, 8)], [0, 1]),
        ([dib(6, 32), png(6)], [1, 0]),
        ([png(6), dib(6, 32)], [0, 1]),
        ([dib(8, 32), png(4)], [0, 1]),
        ([png(8), dib(4, 32)], [1, 0]),
        ([png(3), png(5)], [0, 1]),
        ([png(5), png(3)], [1, 0]),
    ];
    for (shapes, expected) in cases {
        assert_eq!(order(&shapes).unwrap(), expected, "{shapes:?}");
    }
}

#[test]
fn sets_are_ordered_as_windows() {
    let cases: [(&[u32], &[u32]); 5] = [(&[48, 16, 20], &[48, 20, 16]), (&[16, 20, 48], &[48, 20, 16]), (&[3, 5, 4], &[4, 5, 3]), (&[16, 64, 32], &[32, 64, 16]), (&[8, 64, 16, 24], &[64, 24, 16, 8])];
    for (given, expected) in cases {
        assert_eq!(sides(given), expected, "{given:?}");
    }
    for (count, expected) in [(4, vec![1, 0, 3, 2]), (5, vec![0, 1, 2, 3, 4]), (8, vec![5, 4, 7, 6, 1, 0, 3, 2])] {
        assert_eq!(order(&vec![dib(16, 32); count]).unwrap(), expected);
    }
}

#[test]
fn unmeasured_sets_are_not_ordered() {
    for shapes in [vec![dib(16, 32), dib(32, 32), dib(48, 32), dib(48, 32)], vec![dib(16, 4), dib(16, 8), dib(16, 32)], vec![dib(16, 32), dib(32, 32), png(64)], vec![dib(16, 32); 18]] {
        assert!(order(&shapes).is_err(), "{shapes:?}");
    }
}

/// 測った大きさと深さの絵。
fn any_shape() -> impl Strategy<Value = Shape> {
    (1_u32..=256, 1_u32..=256, prop_oneof![Just(Source::Png), Just(Source::Dib(1)), Just(Source::Dib(8)), Just(Source::Dib(24)), Just(Source::Dib(32))])
        .prop_map(|(width, height, source)| Shape { size: Size { width, height }, source })
}

proptest! {
    #[test]
    fn no_pair_goes_both_ways(first in any_shape(), second in any_shape()) {
        let both = before(first, second) && before(second, first);
        prop_assert!(!both);
    }

    #[test]
    fn every_set_keeps_every_frame(shapes in prop::collection::vec(any_shape(), 0..6)) {
        if let Ok(mut places) = order(&shapes) {
            places.sort_unstable();
            prop_assert_eq!(places, (0..shapes.len()).collect::<Vec<_>>());
        }
    }
}
