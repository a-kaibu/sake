//! MS ゴシックの字の濃さの像を CI の Windows の画素 (24 画素の「あ」) と比べる。

use super::Offset;
use std::fmt::Write as _;

use super::{Dropout, GRAY, Offset as Shift, Point, aliased, coverage, fitted_image, gray, image, toned_coverage, placed, sixth, solid};
use crate::ttf::OutlinePoint;
use proptest::prelude::*;
use crate::sysface::FontFile;

#[test]
fn the_coordinates_round_halves_up() {
    // 1/64 画素の 1/2 は大きい方へ (256 単位の em)。
    assert_eq!(placed(2, 1, 256), 1);
    assert_eq!(placed(-2, 1, 256), 0);
    assert_eq!(placed(-6, 1, 256), -1);
    assert_eq!(placed(220, 24, 256), 1320);
    assert_eq!(placed(1000, 60, 1000), 3840);
}

/// MS Gothic のファイルと、字 `code` のグリフの番号。
fn gothic(code: char) -> (FontFile, u16) {
    let file = FontFile::parse(&sake_testkit::machine_font("msgothic.ttc").unwrap()).unwrap();
    let (_, glyph) = *file.faces[0].cmap.iter().find(|(known, _)| *known == u32::from(code)).unwrap();
    (file, glyph)
}

/// 濃さの数字の行の絵 (左端の画素の列 0 から、行 0 は基線の 21 行上)。
fn picture(bold: bool) -> Vec<String> {
    let (file, glyph) = gothic('あ');
    let face = &file.faces[0];
    let image = image(&file.contours(face, glyph).unwrap(), face.upm, |size| face.dropout(size), 24, bold).unwrap();
    let mut rows = vec![[[0u8; 3]; 28]; 24];
    for ((column, row), levels) in image.lit() {
        rows[usize::try_from(row.saturating_add(21)).unwrap()][usize::try_from(column).unwrap()] = levels;
    }
    rows.iter().map(|row| row.iter().flatten().map(u8::to_string).collect::<String>().trim_end_matches('0').to_owned()).collect()
}

#[test]
fn the_letters_match_the_measured_pixels() {
    assert_eq!(picture(false), REGULAR);
    assert_eq!(picture(true), BOLD);
}

/// 合成した太字の濃さ。
const BOLD: [&str; 24] = [
    "",
    "000000000000000000000000011222222221",
    "000000000000000000000000024666666642",
    "000000000000000000000000135666666531",
    "000000000000000000000000135666666531000000000000000001111",
    "00000000000001111111111123566666654334444445555666666666531",
    "00000000000135666666666666666666666666666666666666666666642",
    "00000000000024555555555566666666653222222222111111",
    "000000000000000000000000246666666420000001233332221",
    "0000000000000000000000013566666653100000135666666642",
    "000000000000000000000001356666666666666666666666666655543211",
    "0000000000000000000001245666666666666666666666666666666666666531",
    "0000000000000000012456666666666664200013566666664311245666666666531",
    "000000000000001246666666666666666420002466666664200000002466666666531",
    "0000000000001356666666532356666665310246666666420000000000246666666642",
    "00000000001356666666420002466666665445666666642000000000001356666666531",
    "00000000013566666653100000246666666666666665310000000000000246666666531",
    "00000000024666666531000000135666666666666531000000000000001356666666531",
    "0000000002466666642000000001356666666665310000000000000001356666666642",
    "000000000246666665310000124566666666666531000000000000013566666666531",
    "0000000000246666666555566666666666666653100000011234556666666666531",
    "0000000000002456666666666666542111110000024666666666666666665431",
    "00000000000000001222222211000000000000000002466666666543211",
    "",
];
/// 標準の太さの濃さ。
const REGULAR: [&str; 24] = [
    "",
    "000000000000000000000000011222221",
    "000000000000000000000000024666642",
    "000000000000000000000000135666531",
    "000000000000000000000000135666531000000000000000000001",
    "00000000000001111111111123566654322234444445555666666531",
    "00000000000135666666666666666666666666666666666666666642",
    "00000000000024555555555555666653222222222111111",
    "000000000000000000000000246666420000000001232221",
    "0000000000000000000000013566653100000000135666642",
    "000000000000000000000001356666545556666666666666655543211",
    "0000000000000000000001245666666666666556666666666666666666531",
    "0000000000000000012456666666664200000013566664200011245666666531",
    "000000000000001246666654345666420000002466664200000000002466666531",
    "0000000000001356666531001356665310000246666420000000000000246666642",
    "00000000001356666420000002466665310135666642000000000000001356666531",
    "00000000013566653100000000246666433566665310000000000000000246666531",
    "00000000024666531000000000135666666666531000000000000000001356666531",
    "0000000002466642000000000001356666665310000000000000000001356666642",
    "000000000246665310000000124566666666531000000000000000013566666531",
    "0000000000246666544445566666654456653100000000011234556666666531",
    "0000000000002456666666666542100000000000024666666666666665431",
    "00000000000000001222211000000000000000000002466666543211",
    "",
];

/// MS ゴシックの em 23 の「A」の NATURAL_SYMMETRIC の濃さの表の、上と下の行 (guest/d2dtextbig.golden の測定)。
#[test]
fn the_alphas_match_the_measured_texture() {
    let (file, glyph) = gothic('A');
    let face = &file.faces[0];
    let image = coverage(&file.contours(face, glyph).unwrap(), face.upm, face.dropout(23).unwrap(), 23, Offset { right: 0, down: 0 }).unwrap();
    // 一行の、左端の 12 画素の濃さの 16 進数 (灯らない色は 00)。
    let hex = |at: i64| {
        let lit = image.lit();
        (0..12).flat_map(|column| lit.iter().find(|(place, _)| *place == (column, at)).map_or([0; 3], |(_, levels)| *levels)).fold(String::new(), |mut text, alpha| {
            write!(text, "{alpha:02X}").unwrap();
            text
        })
    };
    assert_eq!(hex(-18), "000000000000000000000000002B76C2E3E3E3A65B0F0000000000000000000000000000");
    assert_eq!(hex(-1), "307CC8E3E3E3D88C41000000000000000000000000000000001B67B2E3E3E3E3A2560B00");
    // 座標の半分を 0 から遠い方へ丸めないと濃くならない、'@' の基線の行の画素。
    let (file, glyph) = gothic('@');
    let face = &file.faces[0];
    let image = coverage(&file.contours(face, glyph).unwrap(), face.upm, Dropout::Off, 23, Offset { right: 0, down: 0 }).unwrap();
    assert_eq!(image.lit().into_iter().find(|(place, _)| *place == (3, 0)).map(|(_, levels)| levels), Some([90, 165, 230]));
}

/// 画素の境に辺のある矩形の角。順は (左下の列, 左下の行, 幅, 高さ) の画素で、行は上が正。
fn corners([left, bottom]: [i64; 2], [wide, tall]: [i64; 2]) -> [[i64; 2]; 4] {
    let (right, top) = (left.strict_add(wide), bottom.strict_add(tall));
    [[left, bottom], [left, top], [right, top], [right, bottom]]
}

/// 矩形の灯る画素 (列, 下向きの行)。
fn inside([left, bottom]: [i64; 2], [wide, tall]: [i64; 2]) -> Vec<(i64, i64)> {
    let mut pixels: Vec<(i64, i64)> = (left..left.strict_add(wide)).flat_map(|column| (bottom..bottom.strict_add(tall)).map(move |row| (column, row.strict_neg().strict_sub(1)))).collect();
    pixels.sort_unstable();
    pixels
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// 画素の境の矩形は、二値でも灰色でも、中の画素の全てをちょうど灯す。
    #[test]
    fn a_whole_pixel_rectangle_lights_its_pixels(at in [-8_i64..8, -8_i64..8], size in [1_i64..8, 1_i64..8]) {
        let points = vec![corners(at, size).map(|[x, y]| Point { x: x.strict_mul(64), y: y.strict_mul(64), on: true }).to_vec()];
        let mut lit = solid(&points, Dropout::Off).unwrap();
        lit.sort_unstable();
        lit.dedup();
        prop_assert_eq!(&lit, &inside(at, size));
        // em の単位が画素の数と同じ面では、単位がそのまま画素になる。
        let outline = vec![corners(at, size).map(|[x, y]| OutlinePoint { x: i16::try_from(x).unwrap(), y: i16::try_from(y).unwrap(), on: true }).to_vec()];
        let mut plain = aliased(&outline, 16, 16).unwrap();
        plain.sort_unstable();
        plain.dedup();
        prop_assert_eq!(&plain, &lit);
        let mut grays = gray(&outline, 16, 16, Shift { right: 0, down: 0 }).unwrap();
        grays.sort_unstable();
        let full: Vec<((i64, i64), u8)> = lit.iter().map(|&pixel| (pixel, u8::try_from(GRAY.strict_mul(GRAY)).unwrap())).collect();
        prop_assert_eq!(grays, full);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    /// 原点を丸ごと画素の分だけずらすと、同じ濃さの像が画素の分だけ移る。
    #[test]
    fn a_whole_pixel_offset_moves_the_image(at in [-8_i64..8, -8_i64..8], size in [1_i64..8, 1_i64..8]) {
        let outline = vec![corners(at, size).map(|[x, y]| OutlinePoint { x: i16::try_from(x).unwrap(), y: i16::try_from(y).unwrap(), on: true }).to_vec()];
        let image = coverage(&outline, 16, Dropout::Off, 16, Shift { right: 0, down: 0 }).unwrap();
        let moved = coverage(&outline, 16, Dropout::Off, 16, Shift { right: 6, down: 5 }).unwrap();
        let shifted: Vec<_> = image.lit().into_iter().map(|((column, row), levels)| ((column.strict_add(1), row.strict_add(1)), levels)).collect();
        prop_assert_eq!(moved.lit(), shifted);
    }
}

proptest! {
    #[test]
    fn a_tone_of_full_counts_covers_as_the_alphas(right in 0_i64..64, down in 0_i64..64, ppem in 8_u32..40) {
        let outline = vec![vec![OutlinePoint { x: 1, y: 1, on: true }, OutlinePoint { x: 9, y: 14, on: true }, OutlinePoint { x: 13, y: 2, on: true }]];
        let shift = Shift { right, down };
        let toned = toned_coverage(&outline, 16, Dropout::Off, ppem, shift, |counts| counts.map(|count| count.wrapping_mul(85).div_ceil(2)));
        prop_assert_eq!(toned, coverage(&outline, 16, Dropout::Off, ppem, shift));
    }
}

proptest! {
    /// 命令を実行した輪郭の像は、輪郭を画素の数だけ右へ動かすと同じ数の列だけ動く。
    #[test]
    fn the_fitted_image_moves_with_whole_pixels(left in 0i64..200, wide in 1i64..200, tall in 64i64..600, by in 1i64..5) {
        let square = |shift: i64| {
            let from = left.saturating_add(shift);
            let to = from.saturating_add(wide);
            vec![[(from, 0), (from, tall), (to, tall), (to, 0)].map(|(x, y)| Point { x, y, on: true }).to_vec()]
        };
        let lit = |shift: i64| fitted_image(&square(shift), Dropout::SmartWithStubs, None).unwrap().lit().into_iter().map(|((column, row), levels)| (column, row, levels)).collect::<Vec<_>>();
        let moved = lit(by.saturating_mul(64)).into_iter().map(|(column, row, levels)| (column.saturating_sub(by), row, levels)).collect::<Vec<_>>();
        let still = lit(0);
        prop_assert!(!still.is_empty());
        prop_assert_eq!(moved, still);
    }
}

proptest! {
    /// 1/6 画素の数は、6 倍を 64 で割ったものに最も近い整数。
    #[test]
    fn a_sixth_is_the_nearest(x in -1_000_000_i64..1_000_000) {
        let off = sixth(x).saturating_mul(64).saturating_sub(x.saturating_mul(6));
        prop_assert!((-31..=32).contains(&off));
    }
}
