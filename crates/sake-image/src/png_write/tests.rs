use proptest::prelude::*;

use super::*;

/// 測ったプログラムが画素を作る決まり。
#[derive(Clone, Copy)]
enum Pattern {
    Constant,
    Gradient,
    Noise,
    Repeat,
    And(u8),
    Rem(u8),
}

/// 測ったプログラムの渡した画素 (`stride` バイトの `height` 行)。
fn pixels(pattern: Pattern, stride: u32, height: u32) -> Vec<u8> {
    let mut seed = 7_u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        seed.to_le_bytes()[2]
    };
    let mut out = Vec::new();
    for y in 0..height {
        for x in 0..stride {
            let [low, ..] = match pattern {
                Pattern::Gradient => x.wrapping_add(y.wrapping_mul(3)),
                Pattern::Repeat => (x % 5).wrapping_mul(40).wrapping_add(y % 3),
                Pattern::Constant | Pattern::Noise | Pattern::And(_) | Pattern::Rem(_) => 0x5a,
            }.to_le_bytes();
            out.push(match pattern {
                Pattern::Noise => noise(),
                Pattern::And(mask) => noise() & mask,
                Pattern::Rem(of) => noise().checked_rem(of).expect("0 で割らない"),
                Pattern::Constant | Pattern::Gradient | Pattern::Repeat => low,
            });
        }
    }
    out
}

/// WIC の画素の並び (青が先、16 ビットは下の桁が先) を PNG の行の並びにする。
fn arranged(mut data: Vec<u8>, sample: Sample, bits: u32) -> Vec<u8> {
    match sample {
        Sample::Rgb8 if bits == 32 => data = data.as_chunks::<4>().0.iter().flat_map(|&[blue, green, red, _]| [red, green, blue]).collect(),
        Sample::Rgb8 => data.as_chunks_mut::<3>().0.iter_mut().for_each(|p| p.swap(0, 2)),
        Sample::Rgba8 => data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2)),
        Sample::Gray16 | Sample::Rgb16 | Sample::Rgba16 => data.as_chunks_mut::<2>().0.iter_mut().for_each(|p| p.swap(0, 1)),
        Sample::Gray1 | Sample::Gray2 | Sample::Gray4 | Sample::Gray8 | Sample::Indexed1 | Sample::Indexed2 | Sample::Indexed4 | Sample::Indexed8 => {}
    }
    data
}

/// 測ったプログラムのパレット。
fn colors(count: u32, translucent: bool) -> Vec<[u8; 4]> {
    (0..count).map(|i| if translucent && i < 2 {
        [0x12, 0x34, 0x56, if i == 0 { 0 } else { 0x80 }]
    } else {
        let [blue, green, red, _] = i.wrapping_mul(0x0001_0305).to_le_bytes();
        [red, green, blue, 0xff]
    }).collect()
}

/// 一件の記録: 形式・大きさ・画素の決まりと、Windows の書いたファイルの長さと CRC-32。
struct Measured {
    sample: Sample,
    size: (u32, u32),
    pattern: Pattern,
    palette: (u32, bool),
    per_metre: Option<[u32; 2]>,
    file: (usize, u32),
}

const fn plain(sample: Sample, size: (u32, u32), pattern: Pattern, file: (usize, u32)) -> Measured {
    Measured { sample, size, pattern, palette: (0, false), per_metre: None, file }
}

const fn indexed(sample: Sample, size: (u32, u32), pattern: Pattern, colors: u32, file: (usize, u32)) -> Measured {
    Measured { sample, size, pattern, palette: (colors, false), per_metre: None, file }
}

use Pattern::{And, Constant, Gradient, Noise, Rem, Repeat};
use Sample::{Gray1, Gray2, Gray4, Gray8, Gray16, Indexed1, Indexed2, Indexed4, Indexed8, Rgb8, Rgb16, Rgba8, Rgba16};

const MEASURED: &[Measured] = &[
    plain(Rgb8, (7, 5), Constant, (108, 0x9d51_8bb4)),
    plain(Rgb8, (7, 5), Gradient, (108, 0xa7b8_6670)),
    plain(Rgb8, (7, 5), Noise, (207, 0x0934_7f40)),
    plain(Rgb8, (7, 5), Repeat, (128, 0x3742_a045)),
    plain(Rgba8, (7, 5), Gradient, (108, 0x6d47_febf)),
    plain(Gray8, (7, 5), Gradient, (109, 0x6f1c_502f)),
    plain(Gray1, (11, 3), Noise, (103, 0xc5d2_a85d)),
    plain(Gray16, (7, 5), Gradient, (114, 0xa4e8_b674)),
    plain(Rgb16, (5, 4), Gradient, (109, 0xacb8_7cc8)),
    plain(Rgba16, (5, 4), Gradient, (112, 0x6222_2420)),
    plain(Rgb8, (1, 1), Noise, (98, 0x4833_f9d4)),
    plain(Rgb8, (200, 120), Gradient, (430, 0x1b08_bec2)),
    plain(Rgb8, (120, 100), Noise, (36202, 0xb415_741b)),
    plain(Rgb8, (200, 120), Repeat, (462, 0x53f8_3747)),
    plain(Gray8, (300, 100), And(3), (10720, 0xa039_4087)),
    plain(Gray8, (300, 100), And(15), (17220, 0xfe43_eed4)),
    plain(Gray8, (300, 100), And(1), (6787, 0x9363_7b57)),
    plain(Gray8, (400, 150), Rem(5), (23134, 0x8866_9284)),
    plain(Gray8, (400, 150), Rem(6), (24504, 0x7178_ddc7)),
    plain(Gray8, (400, 150), Rem(7), (25808, 0xf85a_27f4)),
    Measured { per_metre: Some([3779, 3779]), ..plain(Rgb8, (2, 2), Gradient, (129, 0x88f1_e0e5)) },
    Measured { per_metre: Some([5669, 11368]), ..plain(Rgb8, (2, 2), Gradient, (129, 0x9d2a_ea94)) },
    plain(Rgb8, (2, 2), Gradient, (108, 0xa196_44b9)),
    indexed(Indexed8, (5, 3), Gradient, 256, (892, 0xd5c1_301b)),
    indexed(Indexed8, (5, 3), Gradient, 2, (130, 0xefc9_7803)),
    indexed(Indexed1, (11, 3), Noise, 2, (121, 0x4186_6b58)),
    Measured { palette: (2, true), ..plain(Indexed1, (11, 3), Noise, (135, 0xb485_728f)) },
    indexed(Indexed4, (7, 3), Gradient, 16, (169, 0xff12_3bb0)),
    indexed(Indexed2, (7, 3), Gradient, 4, (127, 0xc5e6_65a4)),
    plain(Gray2, (11, 3), Noise, (106, 0x4775_de52)),
    plain(Gray4, (11, 3), Gradient, (112, 0xd440_496c)),
    plain(Gray1, (20, 2), Noise, (102, 0x7e50_b711)),
    plain(Rgb8, (190, 200), Noise, (114_393, 0xb7a7_91c3)),
    plain(Rgb8, (200, 210), Noise, (126_403, 0x3ac2_0629)),
    plain(Gray1, (800, 150), And(0x11), (4863, 0x9f4d_3332)),
    plain(Gray2, (400, 150), And(0x11), (4863, 0xf58a_31e3)),
    plain(Gray4, (300, 150), And(0x11), (7116, 0x2e63_12dc)),
    plain(Gray4, (300, 150), Noise, (22747, 0x2d6e_6474)),
    plain(Gray4, (300, 150), Gradient, (1099, 0x47f2_c79f)),
    plain(Gray1, (800, 150), And(0x33), (8860, 0x5b61_7a77)),
    indexed(Indexed1, (800, 150), And(0x11), 2, (4881, 0x0d4d_fb6a)),
    indexed(Indexed4, (300, 150), And(0x33), 16, (13305, 0x8001_f6a7)),
    indexed(Indexed8, (300, 150), And(0x33), 256, (25565, 0x2c2e_025a)),
    indexed(Indexed8, (300, 150), Gradient, 256, (2278, 0xff24_32b7)),
    plain(Gray8, (300, 150), Gradient, (627, 0x3207_6fdb)),
];

/// Windows (guest でなく測定のプログラム、docs/measured/windowscodecs.md 「PNG の書き出し」) の書いたファイルと同じバイトになる。
#[test]
fn windows_files_are_reproduced() {
    let mut wrong = Vec::new();
    for (index, case) in MEASURED.iter().enumerate() {
        let (width, height) = case.size;
        // 3 バイトの色の PNG も、測ったプログラムは 3 バイトの画素で渡した。
        let bits = case.sample.bits();
        let stride = (width * bits).div_ceil(8);
        let rows = arranged(pixels(case.pattern, stride, height), case.sample, bits);
        let colors = colors(case.palette.0, case.palette.1);
        let made = file(&Header { width, height, sample: case.sample, per_metre: case.per_metre, colors: &colors, filtering: Filtering::Adaptive, scan: Scan::Progressive }, &rows).expect("書き出せる絵");
        if (made.len(), zlib_rs::crc32::crc32(0, &made)) != case.file {
            wrong.push((index, made.len()));
        }
    }
    assert_eq!(wrong, Vec::new());
}

/// Windows の pHYs の値 (docs/measured/windowscodecs.md)。
#[test]
fn densities_are_cut_in_single_precision() {
    for (dpi, metres) in [
        (96.0, Some(3779)), (96.012, Some(3780)), (84_758.630_320_029_54, Some(3_336_954)), (43_844.970_605_692_15, Some(1_726_179)),
        (86_114.785_199_247_16, Some(3_390_346)), (100_000_000.0, Some(0xEAA9_F900)), (2e8, Some(u32::MAX)), (1e39, Some(u32::MAX)),
        (1.192_092_895_507_812_5e-7, Some(0)), (1.2e-7, Some(0)), (1.19e-7, None), (1e-7, None), (0.0, None), (-1e-30, None), (-10.0, None),
    ] {
        assert_eq!(per_metre(dpi), metres, "{dpi}");
    }
}

proptest! {
    #[test]
    fn densities_grow_with_the_resolution(low in 0.001_f64..1e7, more in 0.0_f64..1e7) {
        let (a, b) = (per_metre(low), per_metre(low + more));
        prop_assert!(a <= b);
        prop_assert!(f64::from(a.unwrap_or(0)) <= low / 0.0254 * 1.000_001);
    }

    #[test]
    fn a_row_holds_the_pixels(width in 1_u32..10000) {
        prop_assert_eq!(row_length(width, Sample::Gray1), Some(usize::try_from(width.div_ceil(8)).expect("長さ")));
        prop_assert_eq!(row_length(width, Sample::Rgb8), Some(usize::try_from(width.saturating_mul(3)).expect("長さ")));
    }

    /// どの画素でも、IDAT を展開してフィルターを戻すと元の行になる。
    #[test]
    fn any_picture_survives_inflation(data in prop::collection::vec(0_u8..6, 30..600), packed: bool) {
        let sample = if packed { Gray4 } else { Gray8 };
        let row = row_length(20, sample).expect("行の長さ");
        let rows = data.chunks_exact(row).flatten().copied().collect::<Vec<u8>>();
        let height = u32::try_from(rows.len().checked_div(row).expect("行")).expect("高さ");
        let made = file(&Header { width: 20, height, sample, per_metre: None, colors: &[], filtering: Filtering::Adaptive, scan: Scan::Progressive }, &rows).expect("書き出せる絵");
        prop_assert_eq!(unfiltered(&made, row), rows);
    }
}

/// 大きい絵を 1 行ずつ渡したとき、Windows が区切りを書き出す行と、IDAT の長さと、ファイルの長さ。
#[test]
fn large_pictures_leave_in_pieces_as_windows_writes_them() {
    for &(sample, size, colors_count, per_metre, flushed, idat, length) in PIECES {
        let (width, height) = size;
        let stride = width.saturating_mul(sample.bits()).div_ceil(8);
        let rows = arranged(pixels(Noise, stride, height), sample, sample.bits());
        let colors = colors(colors_count, true);
        let mut writer = Writer::new(&Header { width, height, sample, per_metre, colors: &colors, filtering: Filtering::Adaptive, scan: Scan::Progressive }).expect("書き出せる絵");
        let (mut made, mut after) = (Vec::new(), Vec::new());
        for (line, row) in (1..).zip(rows.chunks_exact(usize::try_from(stride).expect("長さ"))) {
            let piece = writer.rows(row).expect("行");
            if !piece.is_empty() {
                after.push(line);
                made.extend(piece);
            }
        }
        made.extend(writer.finish().expect("全ての行"));
        assert_eq!((after, lengths_of(&made), made.len()), (flushed.to_vec(), idat.to_vec(), length), "{width}x{height}");
    }
}

/// IDAT の中身の長さ。
fn lengths_of(file: &[u8]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = &file[8..];
    while let Some((&length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_be_bytes(length);
        if after.starts_with(b"IDAT") {
            out.push(length);
        }
        rest = &after[usize::try_from(length).expect("長さ").saturating_add(8)..];
    }
    out
}

type Pieces = (Sample, (u32, u32), u32, Option<[u32; 2]>, &'static [u32], &'static [u32], usize);

const PIECES: &[Pieces] = &[
    (Rgb8, (128, 170), 0, None, &[], &[0xffba, 0x24], 0x1_0040),
    (Rgb8, (128, 169), 0, None, &[], &[0xfe39], 0xfe8f),
    (Rgb8, (128, 171), 0, None, &[171], &[0xffba, 0x1aa], 0x1_01c6),
    (Rgb8, (190, 400), 0, None, &[116, 230, 345], &[0xffba, 0xfff4, 0xfff4, 0x7d67], 0x3_7d83),
    (Gray8, (600, 400), 0, None, &[110, 219, 328], &[0xffba, 0xfff4, 0xfff4, 0xac6c], 0x3_ac88),
    (Indexed8, (600, 400), 32, Some([3779, 3779]), &[110, 219, 328], &[0xff2b, 0xfff4, 0xfff4, 0xacff], 0x3_ad1b),
];

proptest! {
    #[test]
    fn rows_may_arrive_in_any_portions(data in prop::collection::vec(any::<u8>(), 64..4096), portion in 1_usize..40, sample in prop::sample::select(&[Gray4, Gray8, Rgb8][..])) {
        let row = row_length(16, sample).expect("行の長さ");
        let rows = data.chunks_exact(row).flatten().copied().collect::<Vec<u8>>();
        prop_assume!(!rows.is_empty());
        let header = Header { width: 16, height: u32::try_from(rows.len().checked_div(row).expect("行")).expect("高さ"), sample, per_metre: None, colors: &[], filtering: Filtering::Adaptive, scan: Scan::Progressive };
        let mut writer = Writer::new(&header).expect("書き出せる絵");
        let mut made = Vec::new();
        for part in rows.chunks(row.saturating_mul(portion)) {
            let piece = writer.rows(part).expect("行");
            prop_assert!(piece.len().is_multiple_of(0x1_0000));
            made.extend(piece);
        }
        made.extend(writer.finish().expect("全ての行"));
        prop_assert_eq!(Some(made), file(&header, &rows));
    }
}

/// 一つの IDAT のファイルを展開して、1 バイト画素のフィルターを戻す。
fn unfiltered(file: &[u8], row: usize) -> Vec<u8> {
    let start = file.windows(4).position(|kind| kind == b"IDAT").expect("IDAT").saturating_add(4);
    let stream = &file[start..file.len().saturating_sub(16)];
    let mut raw = vec![0; 2000];
    let (inflated, code) = zlib_rs::decompress_slice(&mut raw, stream, zlib_rs::InflateConfig::default());
    assert_eq!(code, zlib_rs::ReturnCode::Ok);
    let mut above = vec![0; row];
    let mut out = Vec::new();
    for line in inflated.chunks_exact(row.saturating_add(1)) {
        let (mut left, mut corner) = (0_u8, 0_u8);
        for (up, &value) in above.iter_mut().zip(&line[1..]) {
            let predicted = match line[0] {
                0 => 0,
                1 => left,
                2 => *up,
                3 => left.midpoint(*up),
                _ => {
                    let guess = i32::from(left).saturating_add(i32::from(*up)).saturating_sub(i32::from(corner));
                    let (_, near) = [left, *up, corner].into_iter().enumerate().map(|(order, value)| ((guess.abs_diff(i32::from(value)), order), value)).min().expect("三つ");
                    near
                }
            };
            corner = *up;
            left = value.wrapping_add(predicted);
            *up = left;
        }
        out.extend(&above);
    }
    out
}

/// Paeth を選ぶ行がある絵 (5x4 の RGBA、WIC の画素は `i * 53 + 7`) を Windows と同じに書く。
#[test]
fn paeth_rows_are_written_as_windows_writes_them() {
    let pixels = (0..80_u32).map(|i| i.wrapping_mul(53).wrapping_add(7).to_le_bytes()[0]).collect();
    let rows = arranged(pixels, Rgba8, 32);
    let made = file(&Header { width: 5, height: 4, sample: Rgba8, per_metre: None, colors: &[], filtering: Filtering::Adaptive, scan: Scan::Progressive }, &rows).expect("書き出せる絵");
    assert_eq!((made.len(), zlib_rs::crc32::crc32(0, &made)), (144, 0x33bd_5f7d));
}
