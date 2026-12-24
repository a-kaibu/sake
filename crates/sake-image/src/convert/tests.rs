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
const PAIRS: [u64; 23] = [
    0x5181_b344_1d3c_5fea,
    0x2960_0dd8_bd1a_1fd4,
    0xf372_29b0_8cb2_bc8b,
    0x335d_2348_c3bb_4cb7,
    0xa60a_9b4b_6ffe_e537,
    0x4cf0_1098_3ea4_4f3a,
    0xcc0e_1d15_cba9_1223,
    0xabec_cba8_49ae_4743,
    0x8845_2d8a_ab88_aec0,
    0x62af_5227_35d8_45b0,
    0x586e_17c0_172f_02ba,
    0xf926_648c_0dd5_aa79,
    0x5fa8_fa95_bc6a_d8a4,
    0xed75_5002_f014_2c2b,
    0xb258_67a5_18a4_29e2,
    0xb396_246e_6a6e_eaf5,
    0x05ac_63dc_a2f1_2389,
    0x0085_7e92_92fe_e107,
    0x36ce_dff0_b3f3_a1cf,
    0xb479_43c6_a1ea_bb71,
    0x3d80_c156_4234_7e86,
    0x89b0_5f64_e9c5_9383,
    0x9e58_ef12_c128_a18a,
];

#[test]
fn conversions_match_the_measured_rules() {
    let (palette, mut expected) = (palette(), PAIRS.iter());
    for (from, row) in Format::ALL.into_iter().zip(0_u32..) {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for (to, column) in Format::ALL.into_iter().zip(0_u32..) {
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
    let wide = || Format::ALL.into_iter().filter(|&format| format.bits() >= 8);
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
    assert_eq!(refused(index, None, index, None), None);
    assert_eq!(refused(Format::Cmyk32, None, color, None), None);
}
