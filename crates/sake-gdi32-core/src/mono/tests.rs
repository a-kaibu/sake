use super::{BLACK, Cells, WHITE, bits, brush, fills, stride, unpack, words};
use proptest::prelude::*;
use sake_geom::Size;
use sake_raster::color::Rgb;

fn picture(size: Size<u32>, seed: u64) -> Vec<Rgb> {
    (0..size.width.saturating_mul(size.height)).map(|at| if seed.rotate_right(at) & 1 == 1 { WHITE } else { BLACK }).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn unpacking_packed_bits_gives_the_pixels_back(width in 0u32..40, height in 0u32..6, seed in any::<u64>()) {
        let size = Size { width, height };
        let pixels = picture(size, seed);
        let packed = bits(&pixels, size);
        prop_assert_eq!(packed.len(), usize::try_from(stride(width).saturating_mul(height)).unwrap());
        let mut unpacked = vec![BLACK; pixels.len()];
        unpack(&mut unpacked, size, &packed);
        prop_assert_eq!(unpacked, pixels);
    }

    #[test]
    fn a_short_bit_string_leaves_the_rest(width in 1u32..40, height in 1u32..6, keep in 0usize..30, seed in any::<u64>()) {
        let size = Size { width, height };
        let packed = bits(&picture(size, seed), size);
        let keep = keep.min(packed.len());
        let gray = Rgb { red: 1, green: 2, blue: 3 };
        let mut pixels = vec![gray; picture(size, seed).len()];
        unpack(&mut pixels, size, &packed[..keep]);
        let row_bytes = usize::try_from(stride(width)).unwrap();
        for (row, line) in pixels.chunks(usize::try_from(width).unwrap()).enumerate() {
            for (column, pixel) in line.iter().enumerate() {
                let at = row.saturating_mul(row_bytes).saturating_add(column / 8);
                prop_assert_eq!(*pixel == gray, at >= keep);
            }
        }
    }

    #[test]
    fn a_brighter_gray_never_has_fewer_white_cells(level in 0u8..255) {
        let white = |gray: u8| brush(Rgb { red: gray, green: gray, blue: gray }).iter().filter(|&&cell| cell == WHITE).count();
        prop_assert!(white(level) <= white(level.saturating_add(1)));
        prop_assert_eq!((white(0), white(255)), (0, 64));
    }

    #[test]
    fn the_words_describe_the_rows(width in 0u32..1000, height in 0u32..1000) {
        let size = Size { width, height };
        prop_assert_eq!(words(size, Cells::Screen), [0, width, height, width.saturating_mul(4), 0x20_0001, 0]);
        prop_assert_eq!(words(size, Cells::Mono), [0, width, height, stride(width), 0x1_0001, 0]);
        let count = usize::try_from(width.saturating_mul(height)).unwrap();
        prop_assert!(fills(count, size));
        prop_assert!(!fills(count.saturating_add(1), size));
    }
}
