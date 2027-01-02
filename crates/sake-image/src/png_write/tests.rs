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
        let made = file(&Picture { width, sample: case.sample, rows: &rows, per_metre: case.per_metre, colors: &colors }).expect("書き出せる絵");
        if (made.len(), zlib_rs::crc32::crc32(0, &made)) != case.file {
            wrong.push((index, made.len()));
        }
    }
    assert_eq!(wrong, Vec::new());
}

proptest! {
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
        let made = file(&Picture { width: 20, sample, rows: &rows, per_metre: None, colors: &[] }).expect("書き出せる絵");
        prop_assert_eq!(unfiltered(&made, row), rows);
    }
}

/// 一つの IDAT のファイルを展開して、1 バイト画素のフィルター (0 から 3) を戻す。
fn unfiltered(file: &[u8], row: usize) -> Vec<u8> {
    let start = file.windows(4).position(|kind| kind == b"IDAT").expect("IDAT").saturating_add(4);
    let stream = &file[start..file.len().saturating_sub(16)];
    let mut raw = vec![0; 2000];
    let (inflated, code) = zlib_rs::decompress_slice(&mut raw, stream, zlib_rs::InflateConfig::default());
    assert_eq!(code, zlib_rs::ReturnCode::Ok);
    let mut above = vec![0; row];
    let mut out = Vec::new();
    for line in inflated.chunks_exact(row.saturating_add(1)) {
        let mut left = 0_u8;
        for (up, &value) in above.iter_mut().zip(&line[1..]) {
            let predicted = match line[0] {
                0 => 0,
                1 => left,
                2 => *up,
                _ => left.midpoint(*up),
            };
            left = value.wrapping_add(predicted);
            *up = left;
        }
        out.extend(&above);
    }
    out
}
