use proptest::prelude::*;

use super::{mixed, shrunk, tap};

proptest! {
    /// 読む画素は画像の中で、一色の画像は同じ色に縮む。半分に割り切れる辺は隣り合う二つを同じ重みで読む。
    #[test]
    fn halving_reads_inside_the_image(width in 1u32..40, height in 1u32..40, color in any::<[u8; 4]>()) {
        let to = [(width / 2).max(1), (height / 2).max(1)];
        for at in 0..to[0] {
            let taken = tap(at, width, to[0]);
            prop_assert!(taken.first < width && taken.second < width && taken.weight < 256);
            if width % 2 == 0 {
                prop_assert_eq!((taken.first, taken.second, taken.weight), (at.saturating_mul(2), at.saturating_mul(2).saturating_add(1), 128));
            }
        }
        let texels = vec![color; usize::try_from(width.saturating_mul(height)).unwrap()];
        let made = shrunk(&texels, [width, height], to);
        prop_assert_eq!(made.len(), usize::try_from(to[0].saturating_mul(to[1])).unwrap());
        prop_assert!(made.iter().all(|texel| *texel == color));
    }

    /// 重みが等しい四つは、和の四分の一を偶数の側に丸める。
    #[test]
    fn even_weights_round_to_even(corners in any::<[u8; 4]>()) {
        let sum: u32 = corners.iter().map(|&part| u32::from(part)).sum();
        let exact = f64::from(sum) / 4.0;
        prop_assert_eq!(f64::from(mixed(corners, 128, 128)), exact.round_ties_even());
    }
}

/// 割り切れない大きさ (7×5) の段は、互換パックの値になる (guest/gl2later.c の seven)。重みが 1/256 に丸まらないと 1 ずれる。
#[test]
fn uneven_sizes_shrink_as_measured() {
    let source: Vec<[u8; 4]> = (0..35_u32)
        .map(|pixel| {
            [0, 1, 2, 3].map(|part| {
                let at = pixel.saturating_mul(4).saturating_add(part);
                let [low, ..] = at.saturating_mul(at).saturating_mul(7).saturating_add(at.saturating_mul(29)).saturating_add(3).to_le_bytes();
                low
            })
        })
        .collect();
    let first = shrunk(&source, [7, 5], [3, 2]);
    let measured = [[0xa0, 0x65, 0x62, 0x83], [0x4c, 0x7e, 0x3e, 0x8c], [0x83, 0x77, 0x64, 0xb5], [0x8e, 0x91, 0xa3, 0xc2], [0xca, 0x50, 0xa4, 0x46], [0x66, 0x6f, 0x45, 0x55]];
    assert_eq!(first, measured);
    assert_eq!(shrunk(&first, [3, 2], [1, 1]), [[0x8b, 0x67, 0x71, 0x69]]);
}
