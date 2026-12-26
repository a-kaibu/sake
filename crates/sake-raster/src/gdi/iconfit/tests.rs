//! アイコンの伸縮の性質。

use super::Along;
use crate::geom::Size;
use super::{Pixel, aligned, fitted, folded, masked};
use proptest::prelude::{prop_assert, prop_assert_eq, proptest};

fn picture(width: usize, height: usize, seed: u32) -> Vec<Pixel> {
    (0..width.saturating_mul(height)).map(|i| u32::try_from(i).unwrap().wrapping_mul(0x9e37_79b9).wrapping_add(seed).to_le_bytes()).collect()
}

#[test]
fn folded_positions_match_the_measured_rows() {
    let row = |source: usize, to: usize| (0..source).map(|i| folded(i, Along { source, to })).collect::<Vec<_>>();
    assert_eq!(row(4, 3), [0, 1, 1, 2]);
    assert_eq!(row(7, 4), [0, 1, 1, 2, 2, 3, 3]);
    assert_eq!(row(8, 2), [0, 0, 0, 1, 1, 1, 1, 2]);
    assert_eq!(row(5, 1), [0, 0, 0, 1, 1]);
}

#[test]
fn aligned_positions_stay_in_the_source() {
    for (source, to) in (1..=64).flat_map(|s| (1..=64).map(move |t| (s, t))) {
        for o in 0..to {
            let (first, second, f) = aligned(o, source, to);
            assert!(first < source && second < source && f < 65536, "{source} → {to}: {o}");
        }
    }
}

proptest! {
    /// 畳んだ位置は、割合の位置に最も近い整数。
    #[test]
    fn folded_positions_are_the_nearest(source in 1usize..5000, to in 1usize..5000, i in 0usize..5000) {
        let exact = i.saturating_mul(to);
        let twice = folded(i, Along { source, to }).saturating_mul(source).abs_diff(exact).saturating_mul(2);
        prop_assert!(twice <= source);
    }

    #[test]
    fn fitted_pictures_have_the_asked_size(sw in 1usize..24, sh in 1usize..24, dw in 1usize..24, dh in 1usize..24, seed: u32) {
        let source = picture(sw, sh, seed);
        prop_assert_eq!(fitted(&source, Size { width: sw, height: sh }, Size { width: dw, height: dh }).len(), dw.saturating_mul(dh));
        let clear: Vec<bool> = source.iter().map(|p| p.first().is_some_and(|&v| v > 127)).collect();
        prop_assert_eq!(masked(&clear, Size { width: sw, height: sh }, Size { width: dw, height: dh }).len(), dw.saturating_mul(dh));
    }

    #[test]
    fn same_size_is_unchanged(w in 1usize..24, h in 1usize..24, seed: u32) {
        let source = picture(w, h, seed);
        let size = Size { width: w, height: h };
        let same = fitted(&source, size, size) == source;
        prop_assert!(same);
    }
}
