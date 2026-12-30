//! DIBSECTION の残りの証明。

use super::*;

/// DIBSECTION の残り: 色表のあるビット数は拒み、他は大きさ 40・正の高さ・行の幅と高さの積・解像度と色の数 0・section NULL。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dib_section_rest() {
    let pick: u8 = kani::any();
    let depth = match pick % 7 {
        0 => Depth::Indexed1,
        1 => Depth::Indexed4,
        2 => Depth::Indexed8,
        3 => Depth::Rgb555,
        4 => Depth::Rgb565,
        5 => Depth::Rgb24,
        _ => Depth::Rgb32,
    };
    let width: u32 = kani::any();
    let height: u32 = kani::any();
    let stride: u32 = kani::any();
    match dib_section_rest(depth, Stored { width, height, stride }) {
        None => assert!(matches!(depth, Depth::Indexed4 | Depth::Indexed8)),
        Some(rest) => {
            assert!(!matches!(depth, Depth::Indexed4 | Depth::Indexed8));
            assert!(rest[0] == 40 && rest[1] == width && rest[2] == height);
            assert_eq!(rest[3], planes_and_bits(depth));
            assert_eq!(rest[3], u32::from(depth.bits()) << 16 | 1);
            assert_eq!(rest[5], stride.wrapping_mul(height));
            assert!(rest[6] == 0 && rest[7] == 0 && rest[9] == rest[8] && rest[13] == 0 && rest[14] == 0);
            assert_eq!(rest[8], if depth == Depth::Indexed1 { 2 } else { 0 });
            assert_eq!(rest[4] == 3, matches!(depth, Depth::Rgb555 | Depth::Rgb565));
        }
    }
}
