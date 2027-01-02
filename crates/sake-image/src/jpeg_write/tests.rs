use proptest::prelude::*;

use super::dct::transform;
use super::plane::{At, components};
use super::tables::Quantizer;
use super::*;

/// 測ったプログラム (wicjpga) の画素: 0 は 0x80、1 は位置の式、2 は線形合同法の乱数。
fn pixels(pattern: u32, stride: u32, height: u32) -> Vec<u8> {
    let mut seed = 1_u32;
    let mut out = Vec::new();
    for y in 0..height {
        for x in 0..stride {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            out.push(match pattern {
                0 => 0x80,
                1 => x.wrapping_mul(7).wrapping_add(y.wrapping_mul(13)).to_le_bytes()[0],
                _ => seed.to_le_bytes()[2],
            });
        }
    }
    out
}

/// 画素の並び・幅・高さ・画素の決まりと、Windows の書いたファイルの長さと CRC-32。
const MEASURED: &[(Pixels, u32, u32, u32, usize, u32)] = &[
    (Pixels::Bgr, 8, 8, 0, 629, 0x8111_7b93),
    (Pixels::Bgr, 16, 16, 0, 629, 0x8096_53fa),
    (Pixels::Gray, 8, 8, 0, 331, 0x09fe_57b2),
    (Pixels::Bgr, 8, 8, 1, 643, 0xf4b4_e6b1),
    (Pixels::Bgr, 16, 16, 1, 791, 0x688e_f520),
    (Pixels::Gray, 8, 8, 1, 343, 0x8e77_6572),
    (Pixels::Bgr, 8, 8, 2, 718, 0x5402_9868),
    (Pixels::Bgr, 16, 16, 2, 855, 0x0810_0de6),
    (Pixels::Gray, 8, 8, 2, 380, 0x1b83_3aa8),
    (Pixels::Bgr, 1, 1, 2, 632, 0x9ed6_1cea),
    (Pixels::Bgr, 17, 9, 2, 845, 0x6f36_4514),
    (Pixels::Bgr, 64, 40, 2, 3030, 0x6892_6eab),
    (Pixels::Gray, 17, 9, 2, 483, 0x5cd5_2d5f),
];

/// 画素の並び・大きさ・JFIF の解像度・画質・間引きと、Windows の書いたファイルの長さと CRC-32 (wicjpgd: 画素は決まり 2)。
type Chosen = (Pixels, [u32; 2], Option<[u16; 2]>, Option<f32>, Sampling, usize, u32);

const CHOSEN: &[Chosen] = &[
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x0000_0000)), Sampling::Quarter, 655, 0xf63c_9339),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3c23_d70a)), Sampling::Quarter, 655, 0xf63c_9339),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3dcc_cccd)), Sampling::Quarter, 667, 0x8361_8f2c),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3e80_0000)), Sampling::Quarter, 701, 0xf241_269a),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3f00_0000)), Sampling::Quarter, 737, 0xee54_720a),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3f40_0000)), Sampling::Quarter, 783, 0x426d_dd85),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3f66_6666)), Sampling::Quarter, 845, 0x6f36_4514),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3f73_3333)), Sampling::Quarter, 899, 0x7182_2cd1),
    (Pixels::Bgr, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3f80_0000)), Sampling::Quarter, 1064, 0x64c5_430b),
    (Pixels::Bgr, [33, 17], Some([0, 0]), None, Sampling::Quarter, 1276, 0x0fdb_af24),
    (Pixels::Bgr, [33, 17], Some([0, 0]), None, Sampling::Quarter, 1276, 0x0fdb_af24),
    (Pixels::Bgr, [33, 17], Some([0, 0]), None, Sampling::HalfWidth, 1453, 0xef3c_5956),
    (Pixels::Bgr, [33, 17], Some([0, 0]), None, Sampling::Full, 1845, 0x7f78_4069),
    (Pixels::Bgr, [33, 17], Some([0, 0]), None, Sampling::HalfHeight, 1481, 0x18df_b164),
    (Pixels::Bgr, [8, 8], None, None, Sampling::Quarter, 700, 0xd3e3_c310),
    (Pixels::Gray, [17, 9], Some([0, 0]), Some(f32::from_bits(0x3f00_0000)), Sampling::Quarter, 423, 0xc8f6_d418),
];

#[test]
fn chosen_options_reproduce_windows_files() {
    let mut wrong = Vec::new();
    for (index, &(kind, [width, height], jfif, quality, sampling, length, crc)) in CHOSEN.iter().enumerate() {
        let rows = pixels(2, width.saturating_mul(kind.bytes()), height);
        let quality = quality.map_or_else(Quality::default, |fraction| Quality::from_fraction(fraction).expect("範囲の中の画質"));
        let header = Header { width, height, pixels: kind, jfif, quality, sampling };
        let made = file(&header, &Custom::default(), &rows).expect("書き出せる絵");
        if (made.len(), zlib_rs::crc32::crc32(0, &made)) != (length, crc) {
            wrong.push((index, made.len()));
        }
    }
    assert_eq!(wrong, Vec::new());
}

proptest! {
    /// 画質は単精度で 100 倍して切り捨て、1 に足りなければ 1。範囲の外は持たない。
    #[test]
    fn a_fraction_is_truncated_in_single_precision(fraction in prop_oneof![-0.5_f32..1.5, any::<f32>()]) {
        let expected = if fraction.is_nan() { Some(1) } else if (0.0..=1.0).contains(&fraction) { Some((1..=100_u8).rev().find(|&whole| f32::from(whole) <= fraction * 100.0).unwrap_or(1)) } else { None };
        let got = Quality::from_fraction(fraction).map(Quality::get);
        prop_assert_eq!(got, expected);
    }

    #[test]
    fn an_integer_quality_is_clamped(value in any::<i32>()) {
        let expected = (1..=100).rev().find(|&whole| whole <= value).unwrap_or(1);
        prop_assert_eq!(i32::from(Quality::from_value(value).get()), expected);
    }
}

#[test]
fn windows_files_are_reproduced() {
    let mut wrong = Vec::new();
    for (index, &(kind, width, height, pattern, length, crc)) in MEASURED.iter().enumerate() {
        let rows = pixels(pattern, width.saturating_mul(kind.bytes()), height);
        let made = file(&Header { width, height, pixels: kind, jfif: Some([0, 0]), quality: Quality::default(), sampling: Sampling::default() }, &Custom::default(), &rows).expect("書き出せる絵");
        if (made.len(), zlib_rs::crc32::crc32(0, &made)) != (length, crc) {
            wrong.push((index, made.len()));
        }
    }
    assert_eq!(wrong, Vec::new());
}

proptest! {
    /// 整数の DCT は、実数の DCT の 8 倍と丸めの分しか違わない。
    #[test]
    fn the_transform_follows_the_definition(samples in prop::collection::vec(any::<u8>(), 64)) {
        let mut block = [0; 64];
        block.copy_from_slice(&samples);
        let made = transform(&block);
        let basis = |at: u32, frequency: u32| {
            let scale = if frequency == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            scale * libm::cos(f64::from(at.saturating_mul(2).saturating_add(1)) * f64::from(frequency) * core::f64::consts::PI / 16.0) / 2.0
        };
        for v in 0..8_u32 {
            for u in 0..8_u32 {
                let mut sum = 0.0;
                for (place, &sample) in (0_u32..).zip(&block) {
                    sum += (f64::from(sample) - 128.0) * basis(place % 8, u) * basis(place / 8, v);
                }
                let got = made.get(usize::try_from(v.saturating_mul(8).saturating_add(u)).expect("番号")).copied().expect("係数");
                prop_assert!((f64::from(got) - sum * 8.0).abs() < 2.0, "{got} {sum}");
            }
        }
    }

    /// 別の解読器で読めて、大きさと成分の数が合い、なめらかな絵は元の画素に近い。
    #[test]
    fn another_decoder_reads_the_picture_back(width in 1_u32..40, height in 1_u32..40, color: bool, base in 0_u8..200) {
        let kind = if color { Pixels::Bgr } else { Pixels::Gray };
        let count = usize::try_from(width.saturating_mul(height).saturating_mul(kind.bytes())).expect("長さ");
        let rows = vec![base; count];
        let made = file(&Header { width, height, pixels: kind, jfif: Some([0, 0]), quality: Quality::default(), sampling: Sampling::default() }, &Custom::default(), &rows).expect("書き出せる絵");
        let mut decoder = zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(&made));
        let decoded = decoder.decode().expect("読める");
        prop_assert!(decoded.iter().all(|&value| value.abs_diff(base) <= 2));
    }
}

proptest! {
    /// 一色の面のブロックは直流だけを持ち、絵の掛からないブロックは隣のブロックと同じ直流になる。
    #[test]
    fn a_flat_picture_has_only_dc(width in 1_u32..40, height in 1_u32..40, level: u8) {
        let header = Header { width, height, pixels: Pixels::Gray, jfif: Some([0, 0]), quality: Quality::default(), sampling: Sampling::default() };
        let rows = vec![level; usize::try_from(width.saturating_mul(height)).expect("長さ")];
        let parts = components(&header, &Custom::default(), &rows);
        let part = parts.first().expect("面");
        prop_assert_eq!((parts.len(), part.sampling(), part.quantizer.id()), (1, 0x11, 0));
        let [dc, ac @ ..] = part.coefficients(At { x: 0, y: 0 });
        prop_assert!(ac.iter().all(|&value| value == 0));
        let beyond = part.coefficients(At { x: width.div_ceil(8), y: height.div_ceil(8) });
        prop_assert_eq!(beyond.first().copied(), Some(dc));
        let steps: Vec<u8> = zigzag(Quantizer::Luma.steps(Quality::default())).collect();
        let (mut sorted, mut all) = (steps.clone(), Quantizer::Luma.steps(Quality::default()).to_vec());
        sorted.sort_unstable();
        all.sort_unstable();
        prop_assert_eq!(sorted, all);
    }
}

/// 画素の並び・幅と高さ・一度に渡す行の数・乱数の画素か、位置が増えた呼び出しの番号とそこまでの長さ、ファイルの長さ。
type Timing = (Pixels, [u32; 2], u32, bool, &'static [(usize, usize)], usize);

const TIMINGS: &[Timing] = &[
    (Pixels::Bgr, [600, 400], 400, true, &[(0, 0x30000)], 216_478),
    (Pixels::Bgr, [600, 400], 8, true, &[(15, 0x10000), (31, 0x20000), (45, 0x30000)], 216_478),
    (Pixels::Bgr, [600, 400], 16, true, &[(7, 0x10000), (15, 0x20000), (22, 0x30000)], 216_478),
    (Pixels::Bgr, [600, 400], 7, true, &[(18, 0x10000), (36, 0x20000), (52, 0x30000)], 216_478),
    (Pixels::Gray, [600, 400], 8, true, &[(17, 0x10000), (34, 0x20000)], 188_888),
    (Pixels::Bgr, [16, 400], 1, false, &[], 1_843),
];

/// Windows が流れへ書くのと同じ呼び出しで、同じ長さが出ていく。
#[test]
fn pieces_leave_when_windows_writes_them() {
    for &(kind, [width, height], step, noisy, jumps, length) in TIMINGS {
        let stride = width.saturating_mul(kind.bytes());
        let rows = if noisy {
            pixels(2, stride, height)
        } else {
            (0..stride.saturating_mul(height)).map(|at| (at / 7).to_le_bytes()[0]).collect()
        };
        let mut writer = Writer::new(&Header { width, height, pixels: kind, jfif: Some([0, 0]), quality: Quality::default(), sampling: Sampling::default() }, &Custom::default()).expect("書き出せる絵");
        let (mut sent, mut made) = (0_usize, Vec::new());
        for (call, part) in rows.chunks(usize::try_from(stride.saturating_mul(step)).expect("長さ")).enumerate() {
            sent = sent.saturating_add(writer.rows(part).expect("行").len());
            if made.last().is_none_or(|&(_, before)| before != sent) && sent != 0 {
                made.push((call, sent));
            }
        }
        sent = sent.saturating_add(writer.finish().expect("全ての行").len());
        assert_eq!((made.as_slice(), sent), (jumps, length), "{width}x{height} {step}");
    }
}

proptest! {
    /// SOF0 の明るさの成分は、間引きの倍率を持つ。
    #[test]
    fn the_luma_carries_the_sampling_factors(width in 1_u32..20, height in 1_u32..20, which in 0_usize..4) {
        let (sampling, byte) = [(Sampling::Quarter, 0x22), (Sampling::HalfWidth, 0x21), (Sampling::Full, 0x11), (Sampling::HalfHeight, 0x12)][which];
        let [wide, high] = sampling.factors();
        prop_assert_eq!((wide << 4) | high, byte);
        let header = Header { width, height, pixels: Pixels::Bgr, jfif: None, quality: Quality::default(), sampling };
        let mut writer = Writer::new(&header, &Custom::default()).map_err(|_| TestCaseError::fail("no writer"))?;
        let mut file = writer.rows(&pixels(3, width.saturating_mul(3), height)).map_err(|_| TestCaseError::fail("no rows"))?;
        file.extend(writer.finish().map_err(|_| TestCaseError::fail("short"))?);
        let start = file.windows(2).position(|pair| pair == [0xFF, 0xC0]).ok_or_else(|| TestCaseError::fail("no frame"))?;
        prop_assert_eq!(file.get(start.saturating_add(11)).copied(), u8::try_from(byte).ok());
    }

    /// 解像度は 0.5 を足して切り捨て、65535 で止める。単精度の ε に足りない値は持たない。
    #[test]
    fn density_rounds_half_up(per_inch in prop_oneof![-10.0_f64..100_000.0, 0.0_f64..2.5e-7, any::<f64>()]) {
        let expected = (per_inch >= f64::from(f32::EPSILON)).then(|| (0..=u16::MAX).rev().find(|&whole| f64::from(whole) - 0.5 <= per_inch).unwrap_or(0));
        let got = density(per_inch);
        prop_assert_eq!(got, expected);
    }
}

/// 測ったプログラム (wiccmyk) の CMYK の画素。決まり 0 は成分ごとの定数、1 は位置の式、2 は線形合同法の乱数。
fn inks(pattern: u32, [width, height]: [u32; 2]) -> Vec<u8> {
    let stride = width.wrapping_mul(4);
    let mut seed = 1_u32;
    (0..stride.wrapping_mul(height))
        .map(|i| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let (x, y) = (i.checked_rem(stride).unwrap_or(0), i.checked_div(stride).unwrap_or(0));
            match pattern {
                0 => i.wrapping_rem(4).wrapping_mul(60).wrapping_add(20).to_le_bytes()[0],
                1 => x.wrapping_mul(2).wrapping_add(y.wrapping_mul(3)).to_le_bytes()[0],
                _ => seed.to_le_bytes()[2],
            }
        })
        .collect()
}

/// CMYK の大きさ・画素の決まり・画質と、Windows の書いたファイルの長さと CRC-32。
const INKED: &[([u32; 2], u32, Option<f32>, usize, u32)] = &[
    ([8, 8], 0, None, 641, 0xabda_b9e4),
    ([16, 16], 0, None, 641, 0xb5fd_08ba),
    ([1, 1], 0, None, 641, 0xd658_3aa7),
    ([16, 16], 1, None, 706, 0xd361_49a1),
    ([13, 9], 2, None, 931, 0x7072_ae67),
    ([16, 16], 2, None, 1059, 0x7d04_b0e9),
    ([16, 16], 2, Some(0.5), 845, 0x984c_622e),
    ([16, 16], 2, Some(1.0), 1543, 0x71db_81f4),
    ([1, 1], 2, None, 640, 0x4591_6e88),
    ([17, 9], 2, None, 1009, 0x020d_cbb2),
    ([33, 24], 2, None, 2123, 0xb976_c33a),
    ([8, 40], 1, None, 739, 0xe489_e32f),
    ([8, 8], 2, None, 764, 0xff2c_5bf1),
];

#[test]
fn windows_cmyk_files_are_reproduced() {
    for &([width, height], pattern, quality, length, check) in INKED {
        let quality = quality.and_then(Quality::from_fraction).unwrap_or_default();
        // CMYK は間引きの指定と JFIF の解像度を持たない。
        for sampling in [Sampling::Quarter, Sampling::Full] {
            let header = Header { width, height, pixels: Pixels::Cmyk, jfif: Some([120, 300]), quality, sampling };
            let written = file(&header, &Custom::default(), &inks(pattern, [width, height])).unwrap();
            assert_eq!((written.len(), zlib_rs::crc32::crc32(0, &written)), (length, check), "{width}x{height} pattern {pattern}");
        }
    }
}
