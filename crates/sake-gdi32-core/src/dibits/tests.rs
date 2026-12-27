use proptest::prelude::*;
use sake_geom::Size;
use sake_num::host_len;

use super::*;
use crate::surface::Depth;

// 画像の各行の下からの番号を、メモリに現れる順で列挙する。
fn memory_rows(height: u32, top_down: bool) -> Vec<u32> {
    let mut rows: Vec<_> = (0..height).collect();
    if top_down {
        rows.reverse();
    }
    rows
}

fn expected(rows: &[u32], line: u32, layout: Layout) -> u32 {
    let index = rows.iter().position(|&n| n == line).unwrap();
    let stride = 7u32.saturating_mul(u32::from(layout.depth().bits())).div_ceil(32).saturating_mul(4);
    u32::try_from(index).unwrap().saturating_mul(stride)
}

#[test]
fn all_scanline_orders_and_offsets() {
    let depths = [Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565, Depth::Rgb24, Depth::Rgb32];
    for h in 1i32..=4 {
        let height = h.unsigned_abs();
        let layouts: Vec<_> = depths.iter().flat_map(|&depth| [h, -h].map(|signed| Layout::new(Size { width: 7, height: signed }, depth).unwrap())).collect();
        for start in 0..=height {
            for lines in 0..=height.saturating_add(1) {
                let wanted = (start..height).take(usize::try_from(lines).unwrap()).collect::<Vec<_>>();
                for &section in &layouts {
                    let original = memory_rows(height, section.top_down());
                    let image = Scanlines { bits: 0, rows: height, start, layout: section };
                    for (buffer, direction) in layouts.iter().flat_map(|&b| [(b, Direction::Read), (b, Direction::Write)]) {
                        let (count, rows) = transfer_rows(direction, buffer, Asked { height, start, lines });
                        assert_eq!(usize::try_from(count).unwrap(), wanted.len());
                        let packed = memory_rows(if direction == Direction::Write { lines } else { count }, buffer.top_down());
                        let memory = Scanlines { bits: 0, rows, start: 0, layout: buffer };
                        for (j, &scan) in (0u32..).zip(&wanted) {
                            assert_eq!(image.address(j), Some(expected(&original, scan, section)));
                            assert_eq!(memory.address(j), Some(expected(&packed, j, buffer)));
                        }
                        assert_eq!(memory.row_offset(rows), None);
                    }
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 8 ビットの標準の色表は、番号の下の 3 ビットが赤、次の 3 ビットが緑、上の 2 ビットが青。
    #[test]
    fn the_color_cube_splits_the_index(index: u8) {
        let quad = cube_quad(index);
        prop_assert_eq!((quad.red >> 5, quad.green >> 5, quad.blue >> 6, quad.reserved), (index % 8, (index >> 3) % 8, index >> 6, 0));
    }

    /// バイト数は画素と色の数の 4 倍で、白黒は 16 ビット境の行の高さ倍。
    #[test]
    fn byte_counts(count in 0u32..100_000, first in 0u32..100_000, width in 0u32..2000, height in 0u32..2000) {
        prop_assert_eq!(quad_bytes(count), host_len(count).saturating_mul(4));
        prop_assert_eq!(pixel_bytes(host_len(count)), quad_bytes(count));
        prop_assert_eq!(piece(first, host_len(count)), host_len(first)..host_len(first).saturating_add(host_len(count)));
        let size = Size { width, height };
        prop_assert_eq!(screen_bytes(size), width.saturating_mul(height).saturating_mul(4));
        prop_assert_eq!(mono_bytes(size), host_len(width.div_ceil(16).saturating_mul(2).saturating_mul(height)));
    }

    /// ビット数の語は面の数の上の 16 ビット。
    #[test]
    fn the_bit_count_is_the_upper_half(planes in 0u32..0x1_0000, bits in 0u32..0x1_0000) {
        prop_assert_eq!(bit_count(bits << 16 | planes), bits);
        prop_assert_eq!(bit_count(SCREEN_PLANES_BITS), crate::mono::SCREEN_BITS);
    }
}

proptest! {
    /// 行の位置は、下から並ぶなら j 行目、上から並ぶなら終わりから j 行目で、範囲の外は `None`。
    #[test]
    fn row_offsets_follow_the_direction(rows in 0u32..100, j in 0u32..120, down: bool) {
        let layout = Layout::new(Size { width: 3, height: if down { -1 } else { 1 } }, Depth::Rgb32).unwrap();
        let side = Scanlines { bits: 0, layout, rows, start: 0 };
        let index = (j < rows).then(|| if down { rows.saturating_sub(1).saturating_sub(j) } else { j });
        prop_assert_eq!(side.row_offset(j), index.map(|index| index.saturating_mul(12)));
    }

    /// 恒等の表は、赤・緑・青のそれぞれで段 i が i * 257。
    #[test]
    fn the_gamma_ramp_is_the_identity(step in 0usize..768) {
        let ramp = gamma_ramp();
        prop_assert_eq!(ramp.len(), 3 * 256 * 2);
        let pair = ramp.as_chunks::<2>().0.get(step).copied().unwrap();
        prop_assert_eq!(usize::from(u16::from_le_bytes(pair)), (step % 256).saturating_mul(257));
    }
}
