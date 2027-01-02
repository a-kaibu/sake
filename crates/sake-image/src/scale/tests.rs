//! 大きさの変換の試験: kikizake の wicscale の Windows の記録の画素と比べる。

use crate::Columns;
use super::taps::{Side, cubic, high_quality, linear, windows};
use super::{Held, Interpolation, Scaler, ScaleRefused};
use crate::convert::Refused;
use crate::convert::tests::{noise, palette};
use crate::{Depth, Format, Rect, Size, copy_row};

const MODES: [Interpolation; 5] = [Interpolation::Nearest, Interpolation::Linear, Interpolation::Cubic, Interpolation::Fant, Interpolation::HighQualityCubic];

/// 答えが単精度の小数になる組か。
fn floats(mode: Interpolation, format: Format) -> bool {
    mode == Interpolation::Fant && matches!(format, Format::Gray16 | Format::Rgba64)
}

const fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

/// 詰めた絵のバイト数。
fn bytes(format: Format, size: Size) -> usize {
    usize::try_from(format.row_bytes(size.width)).unwrap().checked_mul(usize::try_from(size.height).unwrap()).unwrap()
}

/// 詰めた絵 `source` の矩形を、変換が読む行だけ渡して作る。
fn part(scaler: &Scaler, format: Format, from: Size, source: &[u8], shown: Rect) -> Vec<u8> {
    let mut held = Held::default();
    let part = scaler.part(shown, &held).unwrap();
    let bytes = |width| usize::try_from(format.row_bytes(width)).unwrap();
    let mut rows = Vec::new();
    for read in part.reads() {
        assert!(read.fits(from) && read.size.width > 0 && read.size.height == 1);
        let row = source.chunks(bytes(from.width)).nth(usize::try_from(read.y).unwrap()).unwrap();
        let mut line = vec![0; bytes(read.size.width)];
        copy_row(format, row, Columns { x: read.x, width: read.size.width }, &mut line).unwrap();
        rows.push(line);
    }
    part.pixels(&mut held, rows)
}

/// 種 `seed` の絵を変えた画素を、FNV-1a へ足す。
fn hashed(hash: u64, mode: Interpolation, format: Format, seed: u32, from: Size, to: Size) -> u64 {
    let source = noise(seed, bytes(format, from));
    let scaler = Scaler::new(mode, format, Some(&palette()), from, to).unwrap();
    assert_eq!(scaler.size(), to);
    part(&scaler, format, from, &source, Rect::whole(to)).iter().fold(hash, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// 記録の rgrid ケース (九つの形式の六つの大きさ) と fmt ケース (十五の形式) の、補間ごとに全ての画素をつないだ FNV-1a。
const RECORDS: [[u64; 2]; 5] = [
    [0x512b_70e3_436e_145a, 0xf936_e29c_8b0a_7651],
    [0x8027_8002_1490_94da, 0xc39d_c345_11a7_3f43],
    [0xf934_1684_89cc_f7cf, 0xdb48_e6f3_78eb_ce1e],
    [0x737a_099c_437a_3ba3, 0xa6fa_9821_41ef_f8ce],
    [0x8461_95ef_7118_f593, 0xfca2_8350_8530_9798],
];

#[test]
fn pictures_match_the_measured_rules() {
    let grid = [
        Format::Gray8,
        Format::Bgr24,
        Format::Bgra32,
        Format::Pbgra32,
        Format::Gray16,
        Format::Rgb48,
        Format::Rgba64,
        Format::Rgba32,
        Format::Alpha8,
    ];
    let sizes = [((3, 4), (7, 5)), ((5, 3), (2, 8)), ((4, 4), (9, 9)), ((8, 6), (3, 13)), ((6, 2), (6, 7)), ((7, 7), (3, 3))];
    // 記録の並び。
    let kinds = [
        Format::BlackWhite,
        Format::Gray4,
        Format::Gray8,
        Format::Gray16,
        Format::Bgr565,
        Format::Bgr24,
        Format::Bgra32,
        Format::Pbgra32,
        Format::Rgba32,
        Format::Rgb48,
        Format::Rgba64,
        Format::Cmyk32,
        Format::Index(Depth::Four),
        Format::Index(Depth::Eight),
        Format::Alpha8,
    ];
    for ((mode, order), records) in MODES.into_iter().zip(0_u32..).zip(RECORDS) {
        let mut hashes = [0xcbf2_9ce4_8422_2325; 2];
        for format in grid.into_iter().filter(|&format| !floats(mode, format)) {
            for ((from, to), seed) in sizes.into_iter().zip(70_000 + 100 * order..) {
                hashes[0] = hashed(hashes[0], mode, format, seed, size(from.0, from.1), size(to.0, to.1));
            }
        }
        for (format, seed) in kinds.into_iter().zip((100 + order..).step_by(5)).filter(|&(format, _)| !floats(mode, format)) {
            hashes[1] = hashed(hashes[1], mode, format, seed, size(7, 5), size(11, 3));
        }
        assert_eq!(hashes, records, "{mode:?}");
    }
}

/// 記録の bigread-whole ケース (3x3 から 2049x2049) の、補間ごとの全ての画素の FNV-1a。
#[test]
fn large_pictures_match_the_records() {
    let records = [0xc978_506b_52da_8cc8, 0xb6a0_ba66_8198_3c0f, 0x8239_46c6_b061_7cd4, 0x8106_2457_71b3_d4c8, 0xcd0b_d19a_67a1_a927];
    for (mode, record) in MODES.into_iter().zip(records) {
        assert_eq!(hashed(0xcbf2_9ce4_8422_2325, mode, Format::Gray8, 62, size(3, 3), size(2049, 2049)), record, "{mode:?}");
    }
}

/// 出力の一部は、源の要る所だけを読んで作っても、全体のその部分と同じ。
#[test]
fn parts_are_parts_of_the_whole() {
    for mode in MODES {
        for (from, to) in [(size(9, 7), size(23, 5)), (size(31, 12), size(4, 29)), (size(1, 6), size(5, 6))] {
            for format in [Format::Bgr24, Format::Rgba32, Format::Index(Depth::Four), Format::BlackWhite] {
                let source = noise(from.width, bytes(format, from));
                let scaler = Scaler::new(mode, format, Some(&palette()), from, to).unwrap();
                let whole = part(&scaler, format, from, &source, Rect::whole(to));
                let stride = usize::try_from(scaler.format().row_bytes(to.width)).unwrap();
                for shown in [
                    Rect { x: to.width - 1, y: 0, size: size(1, to.height) },
                    Rect { x: 1, y: to.height - 2, size: size(2, 1) },
                    Rect { x: 0, y: 1, size: size(to.width - 1, 2) },
                ] {
                    let mut expected = Vec::new();
                    for row in whole.chunks(stride).skip(usize::try_from(shown.y).unwrap()).take(usize::try_from(shown.size.height).unwrap()) {
                        let mut line = vec![0; usize::try_from(scaler.format().row_bytes(shown.size.width)).unwrap()];
                        copy_row(scaler.format(), row, Columns { x: shown.x, width: shown.size.width }, &mut line).unwrap();
                        expected.extend(line);
                    }
                    assert_eq!(part(&scaler, format, from, &source, shown), expected, "{mode:?} {format:?} {shown:?}");
                }
                assert!(scaler.part(Rect { x: 1, y: 0, size: to }, &Held::default()).is_none());
                assert!(scaler.part(Rect { x: 0, y: 0, size: size(1, 0) }, &Held::default()).is_none());
            }
        }
    }
}

#[test]
fn formats_match_the_measured_ones() {
    let made = |mode, format| Scaler::new(mode, format, Some(&palette()), size(1, 1), size(1, 1)).map(|scaler| scaler.format());
    for mode in MODES {
        let own = mode == Interpolation::HighQualityCubic;
        for format in Format::ALL {
            if floats(mode, format) {
                assert_eq!(made(mode, format), Err(ScaleRefused::FloatAnswer), "{mode:?} {format:?}");
                continue;
            }
            let expected = match format {
                Format::Gray16 | Format::Rgb48 | Format::Rgba64 | Format::Alpha8 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 if own => Ok(format),
                Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 => Ok(Format::Gray8),
                Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Pbgra32 => Ok(format),
                Format::Bgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Alpha8 => Ok(Format::Bgra32),
                Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Index(_) => Ok(Format::Pbgra32),
            };
            assert_eq!(made(mode, format), expected, "{mode:?} {format:?}");
        }
    }
}

#[test]
fn refusals_name_their_reason() {
    let made = |from, to| Scaler::new(Interpolation::Linear, Format::Index(Depth::Eight), None, from, to).err();
    assert_eq!(made(size(1, 1), size(1, 1)), Some(ScaleRefused::Conversion(Refused::SourcePalette)));
    for wrong in [size(0, 1), size(1, 0), size((1 << 24) + 1, 1), size(1, u32::MAX)] {
        assert_eq!(made(wrong, size(1, 1)), Some(ScaleRefused::Extent));
        assert_eq!(made(size(1, 1), wrong), Some(ScaleRefused::Extent));
    }
}

/// 三次の重さは、倍精度で正確に求めた曲線を丸めた値で、和は 65536。
#[test]
fn cubic_weights_are_the_curve() {
    // 64 倍の拡大なら、中心の端数が 64 等分の全てを通る。
    for taps in cubic(Side { from: 9, to: 9 * 128, start: 0, count: 9 * 128 }) {
        assert_eq!(taps.iter().map(|tap| tap.weight).sum::<i32>(), 0x1_0000);
    }
    let weights = cubic(Side { from: 4, to: 4, start: 1, count: 1 });
    assert_eq!(weights.concat().iter().map(|tap| (tap.at, tap.weight)).collect::<Vec<_>>(), [(0, 0), (1, 0x1_0000), (2, 0), (3, 0)]);
    let halves = cubic(Side { from: 4, to: 2, start: 0, count: 1 });
    assert_eq!(halves.concat().iter().map(|tap| (tap.at, tap.weight)).collect::<Vec<_>>(), [(0, -0x1000), (0, 0x9000), (1, 0x9000), (2, -0x1000)]);
    let line = linear(Side { from: 4, to: 2, start: 1, count: 1 });
    assert_eq!(line.concat().iter().map(|tap| (tap.at, tap.weight)).take(2).collect::<Vec<_>>(), [(2, 128), (3, 128)]);
}

/// 高品質の三次の窓は、源の中に収まり、和が 1 に近い。
#[test]
fn high_quality_windows_stay_inside() {
    for (from, to) in [(1, 1), (1, 9), (5, 5), (40, 3), (3, 40), (1000, 7)] {
        let side = Side { from, to, start: 0, count: to };
        for (taps, at) in high_quality(side).into_iter().zip(0..) {
            assert!(windows(side, at).eq(taps.iter().map(|tap| tap.at)));
            assert!(taps.iter().all(|tap| tap.at < from) && taps.windows(2).all(|pair| pair[0].at + 1 == pair[1].at));
            let sum: f32 = taps.iter().map(|tap| tap.weight).sum();
            assert!((sum - 1.0).abs() < 1.0e-5, "{from} {to} {sum}");
        }
    }
}

/// 源と同じ大きさなら、行をそのまま変えたものは、大きさの変換の計算と同じ。
#[test]
fn rows_of_the_same_size_only_change_their_format() {
    let from = size(7, 3);
    for mode in MODES {
        for format in [Format::Gray8, Format::Bgr24] {
            let source = noise(5, bytes(format, from));
            let scaler = Scaler::new(mode, format, None, from, from).unwrap();
            assert_eq!(scaler.converted(7, &source), part(&scaler, format, from, &source, Rect::whole(from)), "{mode:?} {format:?}");
        }
    }
}

proptest::proptest! {
    /// 同じ大きさの行の変換は行ごとに独立で、答える形式の行の長さになる。
    #[test]
    fn converted_rows_do_not_depend_on_each_other(mode in 0..MODES.len(), width in 1_u32..9, first in 0_u32..4, more in 0_u32..4, seed: u32) {
        let format = Format::Bgr24;
        let scaler = Scaler::new(MODES[mode], format, None, size(width, 1), size(width, 1)).unwrap();
        let line = bytes(format, size(width, 1));
        let source = noise(seed, bytes(format, size(width, first.saturating_add(more))));
        let (head, tail) = source.split_at(line.saturating_mul(usize::try_from(first).unwrap()));
        let whole = scaler.converted(width, &source);
        proptest::prop_assert_eq!(&whole, &[scaler.converted(width, head), scaler.converted(width, tail)].concat());
        proptest::prop_assert_eq!(whole.len(), bytes(scaler.format(), size(width, first.saturating_add(more))));
    }

    /// 読めた行が増えると作り終える行は減らず、全部を読めば全部の行ができる。
    #[test]
    fn rows_complete_as_reads_arrive(mode in 0..MODES.len(), from in (1_u32..20, 1_u32..20), to in (1_u32..20, 1_u32..20), read in 0_usize..64) {
        let (from, to) = (size(from.0, from.1), size(to.0, to.1));
        let scaler = Scaler::new(MODES[mode], Format::Gray8, None, from, to).unwrap();
        let part = scaler.part(Rect::whole(to), &Held::default()).unwrap();
        proptest::prop_assert!(part.completed(read) <= part.completed(read.saturating_add(1)));
        proptest::prop_assert_eq!(part.completed(part.reads().len()), to.height);
    }
}
