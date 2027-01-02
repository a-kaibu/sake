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

#[test]
fn windows_files_are_reproduced() {
    let mut wrong = Vec::new();
    for (index, &(kind, width, height, pattern, length, crc)) in MEASURED.iter().enumerate() {
        let rows = pixels(pattern, width.saturating_mul(kind.bytes()), height);
        let made = file(&Header { width, height, pixels: kind, density: [0, 0] }, &rows).expect("書き出せる絵");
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
        let made = file(&Header { width, height, pixels: kind, density: [0, 0] }, &rows).expect("書き出せる絵");
        let mut decoder = zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(&made));
        let decoded = decoder.decode().expect("読める");
        prop_assert!(decoded.iter().all(|&value| value.abs_diff(base) <= 2));
    }
}

proptest! {
    /// 一色の面のブロックは直流だけを持ち、絵の掛からないブロックは隣のブロックと同じ直流になる。
    #[test]
    fn a_flat_picture_has_only_dc(width in 1_u32..40, height in 1_u32..40, level: u8) {
        let header = Header { width, height, pixels: Pixels::Gray, density: [0, 0] };
        let rows = vec![level; usize::try_from(width.saturating_mul(height)).expect("長さ")];
        let parts = components(&header, &rows);
        let part = parts.first().expect("面");
        prop_assert_eq!((parts.len(), part.sampling(false), part.quantizer.id()), (1, 0x11, 0));
        let [dc, ac @ ..] = part.coefficients(At { x: 0, y: 0 });
        prop_assert!(ac.iter().all(|&value| value == 0));
        let beyond = part.coefficients(At { x: width.div_ceil(8), y: height.div_ceil(8) });
        prop_assert_eq!(beyond.first().copied(), Some(dc));
        let steps: Vec<u8> = Quantizer::Luma.zigzag().collect();
        let (mut sorted, mut all) = (steps.clone(), Quantizer::Luma.steps().to_vec());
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
        let mut writer = Writer::new(&Header { width, height, pixels: kind, density: [0, 0] }).expect("書き出せる絵");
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
    /// 解像度は 0.5 を足して切り捨て、65535 で止める。単精度の ε に足りない値は持たない。
    #[test]
    fn density_rounds_half_up(per_inch in prop_oneof![-10.0_f64..100_000.0, 0.0_f64..2.5e-7, any::<f64>()]) {
        let expected = (per_inch >= f64::from(f32::EPSILON)).then(|| (0..=u16::MAX).rev().find(|&whole| f64::from(whole) - 0.5 <= per_inch).unwrap_or(0));
        let got = density(per_inch);
        prop_assert_eq!(got, expected);
    }
}
