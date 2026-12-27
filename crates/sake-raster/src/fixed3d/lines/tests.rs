//! 深度の画素の写しの性質。行を一つずつ組み立てる素直な写しと比べる。

use super::{Lines, narrow, turned, unturned, widened};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert_eq, proptest};

/// 行の並び (一行は画素の 2 byte の並びと、行の残りの byte)。幅と行の残りの長さは全ての行で同じ。
fn rows() -> impl Strategy<Value = (usize, usize, Vec<(Vec<u16>, Vec<u8>)>)> {
    (1..9usize, 0..5usize).prop_flat_map(|(width, rest)| (Just(width), Just(width.saturating_mul(2).saturating_add(rest)), vec((vec(any::<u16>(), width), vec(any::<u8>(), rest)), 0..9)))
}

/// 行の並びを byte の並びにする。
fn laid(rows: &[(Vec<u16>, Vec<u8>)]) -> Vec<u8> {
    rows.iter().flat_map(|(pixels, rest)| pixels.iter().flat_map(|pixel| pixel.to_le_bytes()).chain(rest.iter().copied())).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn widened_reads_each_pixel((width, pitch, rows) in rows()) {
        let expected: Vec<u32> = rows.iter().flat_map(|(pixels, _)| pixels.iter().map(|pixel| u32::from(*pixel).saturating_mul(256))).collect();
        prop_assert_eq!(widened(&laid(&rows), Lines { pitch, width }), expected);
    }

    #[test]
    fn narrow_writes_only_the_pixels((width, pitch, rows) in rows(), source in vec(any::<u32>(), 72)) {
        let count = rows.len().saturating_mul(width);
        let depths: Vec<u32> = source.into_iter().take(count).collect();
        let mut pixels = laid(&rows);
        narrow(&depths, &mut pixels, Lines { pitch, width });
        // 置き場の下の 8 ビット (ステンシル) と上の 8 ビットは画素に残らない。
        let written: Vec<(Vec<u16>, Vec<u8>)> = depths
            .chunks(width)
            .zip(&rows)
            .map(|(line, (_, rest))| (line.iter().map(|depth| u16::try_from((depth >> 8) & 0xFFFF).unwrap_or(0)).collect(), rest.clone()))
            .collect();
        prop_assert_eq!(pixels, laid(&written));
    }

    /// 32 ビットの画素は、置き場にして戻すと同じで、行の残りの byte は変わらない。置き場の下の 8 ビットは画素の上の 8 ビット。
    #[test]
    fn turned_pixels_come_back(width in 1..9usize, rest in 0..5usize, source in vec(any::<u8>(), 0..200)) {
        let pitch = width.saturating_mul(4).saturating_add(rest);
        let lines = Lines { pitch, width };
        let whole = source.len().checked_div(pitch).unwrap_or(0).saturating_mul(pitch);
        let pixels: Vec<u8> = source.into_iter().take(whole).collect();
        let depths = turned(&pixels, lines);
        for (depth, pixel) in depths.iter().zip(pixels.chunks_exact(pitch).flat_map(|row| row.as_chunks::<4>().0.iter().take(width))) {
            prop_assert_eq!(depth.to_le_bytes()[0], pixel[3]);
        }
        let mut back = pixels.clone();
        unturned(&depths, &mut back, lines);
        prop_assert_eq!(back, pixels);
    }
}
