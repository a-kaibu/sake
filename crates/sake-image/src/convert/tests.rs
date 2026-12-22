//! 形式の変換の試験: kikizake の Windows の記録の全ての組の画素と比べる。

use super::{Conversion, Refused};
use crate::palette::Palette;
use crate::{Depth, Format};

/// kikizake の xorshift32 の画素。
pub(crate) fn noise(seed: u32, count: usize) -> Vec<u8> {
    let mut state = seed;
    (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

/// kikizake の 16 色のパレット。5 番だけ透明度が 0x40。
pub(crate) fn palette() -> Palette {
    let color = |i: u8| {
        let byte = |step: u8| i.wrapping_mul(step);
        u32::from_le_bytes([byte(71), !byte(13), byte(17), if i == 5 { 0x40 } else { 0xff }])
    };
    Palette::custom((0..16).map(color).collect()).unwrap()
}

/// 行ごとに詰めた絵を変える。
fn converted(conversion: &Conversion, width: u32, source: &[u8]) -> Vec<u8> {
    let bytes = |format: Format| usize::try_from(format.row_bytes(width)).unwrap();
    let mut out = Vec::new();
    for row in source.chunks(bytes(conversion.from())) {
        let mut target = vec![0; bytes(conversion.to())];
        conversion.row(width, row, &mut target);
        out.extend(target);
    }
    out
}

/// kikizake の pair ケース (8x4、種はケースの番号) の、元の形式ごとに全ての先の画素をつないだ FNV-1a。Windows の記録から求めた値。
const PAIRS: [u64; 22] = [
    0xc266_b3d8_2009_f04c,
    0xbec7_9678_84a4_c0c7,
    0x2ada_1965_2cd6_616c,
    0x704e_67b3_6e42_a185,
    0x2bc8_186e_d801_ff15,
    0x472c_3cf4_524f_67cc,
    0x4a9f_eed0_91cc_f0bb,
    0xdbab_2025_2251_9eee,
    0x1e3f_e6e5_7a9d_fd07,
    0x1e1b_59d9_a4c8_35ce,
    0x1224_dd07_6490_efd7,
    0xfafc_83ad_075a_fdc7,
    0xc734_f41f_47f8_b775,
    0x5eae_56b9_5aae_c345,
    0x85df_8b84_e151_e048,
    0x140d_8d47_c059_b108,
    0x5410_43a8_0b98_c49f,
    0x3e2f_475c_8cef_7dcf,
    0x410f_7c10_59f6_d971,
    0xa8d9_5988_fe9a_db15,
    0x8fd6_5813_2770_6981,
    0x8ea5_321d_3974_8dc8,
];

#[test]
fn conversions_match_the_measured_rules() {
    let (palette, mut expected) = (palette(), PAIRS.iter());
    for (from, row) in Format::ALL.into_iter().zip(0_u32..) {
        if from == Format::Cmyk32 {
            continue;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for (to, column) in Format::ALL.into_iter().zip(0_u32..).filter(|&(to, _)| to != Format::Cmyk32) {
            let source = noise(row * 23 + column + 1, usize::try_from(from.row_bytes(8) * 4).unwrap());
            let conversion = Conversion::new(from, Some(&palette), to, Some(&palette)).unwrap();
            assert_eq!((conversion.from(), conversion.to()), (from, to));
            for byte in converted(&conversion, 8, &source) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        assert_eq!(Some(&hash), expected.next(), "{from:?}");
    }
}

/// 一行の中で組を分けても、画素は一つずつ変えた時と同じ。
#[test]
fn long_rows_convert_like_single_pixels() {
    let palette = palette();
    let wide = || Format::ALL.into_iter().filter(|&format| format != Format::Cmyk32 && format.bits() >= 8);
    for from in wide() {
        for to in wide() {
            let conversion = Conversion::new(from, Some(&palette), to, Some(&palette)).unwrap();
            let source = noise(7, usize::try_from(from.row_bytes(600)).unwrap());
            assert_eq!(converted(&conversion, 600, &source), converted(&conversion, 1, &source), "{from:?} {to:?}");
        }
    }
}

/// 行の端数のビットは、変換では残り、同じ形式の写しでは元のビットになる。
#[test]
fn bits_past_a_row_are_kept() {
    for (to, expected) in [(Format::BlackWhite, [0xe5, 0xa5]), (Format::Gray2, [0xfd, 0xa5]), (Format::Gray4, [0xff, 0xf5])] {
        let mut target = [0xa5; 2];
        Conversion::new(Format::Bgra32, None, to, None).unwrap().row(3, &[0xff; 12], &mut target);
        assert_eq!(target, expected, "{to:?}");
    }
    let (one, mut target) = (Format::Index(Depth::One), [0]);
    Conversion::new(one, None, one, None).unwrap().row(3, &[0x5a], &mut target);
    assert_eq!(target, [0x5a]);
}

#[test]
fn missing_palettes_are_refused() {
    let (index, color, palette) = (Format::Index(Depth::Four), Format::Bgra32, palette());
    let refused = |from, source, to, target| Conversion::new(from, source, to, target).err();
    assert_eq!(refused(index, None, color, Some(&palette)), Some(Refused::SourcePalette));
    assert_eq!(refused(color, Some(&palette), index, None), Some(Refused::TargetPalette));
    assert_eq!(refused(Format::Cmyk32, None, color, None), Some(Refused::Cmyk));
    assert_eq!(refused(color, None, Format::Cmyk32, None), Some(Refused::Cmyk));
    assert_eq!(refused(index, None, index, None), None);
    assert_eq!(refused(Format::Cmyk32, None, Format::Cmyk32, None), None);
}
