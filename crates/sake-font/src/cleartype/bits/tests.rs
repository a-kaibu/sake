//! 標本の像の合成と濃さ。

use super::Smear;
use super::{Samples, Six, folded};
use proptest::prelude::*;

/// 絵 (左が最初の標本) の標本。
fn six(picture: &str) -> Six {
    picture.bytes().zip(0i64..).filter(|(mark, _)| *mark == b'#').map(|(_, at)| Six::span(at..at.saturating_add(1))).fold(Six::default(), Six::or)
}

/// 絵の行の並びの像 (一行に `width` 画素)。
fn samples(width: usize, rows: &[&str]) -> Samples {
    let cells = rows.iter().flat_map(|row| row.split(' ').map(six)).collect::<Vec<_>>();
    assert_eq!(cells.len(), width.saturating_mul(rows.len()));
    Samples { left: 0, right: i64::try_from(width).unwrap(), top: 0, width, cells }
}

#[test]
fn the_samples_keep_every_lit_column() {
    // 行 0 の列 -1 から 7 と、行 -6 の列 13。
    let image = Samples::of(&[(-6, vec![(13, 14)]), (0, vec![(-1, 3), (2, 8)])], 2).unwrap();
    assert_eq!((image.left, image.top, image.width), (-2, -2, 8));
    let lit: Vec<(usize, Six)> = image.cells.iter().copied().enumerate().filter(|(_, cell)| !cell.is_empty()).collect();
    // 上から数えて行 0 は標本の行 9 (画素の行 -1 の一番下)、行 -6 は標本の行 15。
    assert_eq!(lit, [(9 * 8 + 1, six(".....#")), (9 * 8 + 2, six("######")), (9 * 8 + 3, six("##....")), (15 * 8 + 4, six(".#...."))]);
    assert_eq!(Samples::of(&[(3, Vec::new())], 0), None);
}

#[test]
fn the_bold_cells_smear_and_fill() {
    // 二つの画素が重なる所は全て灯り、一つだけならその標本のまま。
    let smeared = samples(5, &["...#.. ...... #..... ...... ......"]).bold(Smear { right: 1, up: 0 });
    assert_eq!(smeared, samples(5, &["...#.. ...#.. #..... #..... ......"]));
    let filled = samples(5, &["....## ##.... ...... ...... ......"]).bold(Smear { right: 2, up: 0 });
    assert_eq!(filled, samples(5, &["....## ###### ###### ##.... ......"]));
}

#[test]
fn the_bold_rows_take_the_larger_number() {
    let cases = [
        // 含む方が残る。
        ("##....", "####..", "####.."),
        ("......", "..#...", "..#..."),
        // 左右に分かれた標本は重ならず、左の組の数の多い方だけが残る (CI の Windows の 60 画素の太字)。
        ("....##", "#.....", "#....."),
        ("#.....", ".#####", ".#####"),
        ("...##.", "..#...", "...##."),
        ("##....", ".#####", "##...."),
    ];
    for (over, under, kept) in cases {
        assert_eq!(six(over).raised(six(under)), six(kept), "{over} {under}");
    }
    // 行ごとに一つ下の行と比べ、二回なら二つ下まで届く。
    assert_eq!(samples(1, &["......", "......", "###...", "......"]).bold(Smear { right: 0, up: 2 }), samples(1, &["###...", "###...", "###...", "......"]));
}

#[test]
fn a_full_pixel_colors_its_neighbours() {
    let full = ["...... ...... ###### ...... ......"; 5];
    let image = samples(5, &full).levels();
    // 赤と青の窓は左右へ 2 標本ずつずれるので、左の画素の青と右の画素の赤に 2/6 が乗り、この画素の赤と青は 4/6。
    assert_eq!(image.lit(), [((1, 0), [0, 0, 2]), ((2, 0), [4, 6, 4]), ((3, 0), [2, 0, 0])]);
    assert_eq!(image.columns(), (0, 5));
}

/// CI の Windows で測った、重なる文字の濃さの和 (前の 3 桁) が表に無くて変わった組 (後の 3 桁)。測った 211 通りの和の、他は和のまま。
const FOLDED: &str = "\
    003002 004013 014013 015024 025024 026135 033023 034024 035135 036135 044134 046135 103102 104113 114113 \
    115124 125124 126135 136135 144134 145135 146246 156246 203202 204213 214213 215224 225224 226235 236235 \
    255245 256246 266356 300200 301201 302202 303313 304313 314313 315324 325324 326335 330320 336335 365355 \
    366356 400310 401311 402312 403313 404313 410310 411311 412312 413313 414424 415424 425424 426435 430420 \
    436435 440431 441431 510420 511421 512422 513423 514424 520420 521421 522422 523423 524424 525424 530531 \
    535435 536435 541531 546446 552542 620531 621531 622532 623533 624534 625534 630531 631531 632532 633533 \
    634534 635534 636545 640531 641642 645545 646545 651642 652642 656556 662653 663653";

#[test]
fn every_level_goes_to_the_nearest_shade() {
    let shades: sake_ordered::BTreeSet<[u8; 3]> = (0..super::shades::PAIRED).map(super::shades::shade).collect();
    assert_eq!(shades.len(), 115);
    let digits = |text: &str| <[u8; 3]>::try_from(text.bytes().map(|digit| digit - b'0').collect::<Vec<u8>>()).unwrap();
    for pair in FOLDED.split_whitespace() {
        let (sum, folded) = pair.split_at(3);
        assert_eq!(super::folded(digits(sum)), digits(folded), "{sum}");
    }
    for at in 0..343_u16 {
        let levels = [at / 49, at / 7 % 7, at % 7].map(|level| u8::try_from(level).unwrap());
        let distance = |shade: &[u8; 3]| shade.iter().zip(levels).map(|(one, other)| i32::from(*one).abs_diff(i32::from(other)).pow(2)).sum::<u32>();
        let nearest = shades.iter().min_by_key(|shade| (distance(shade), **shade)).unwrap();
        assert_eq!(super::folded(levels), *nearest);
        assert_eq!(super::shades::listed(levels), shades.contains(&levels));
    }
}

proptest! {
    /// 範囲の標本が無いのは、0 から 6 へ切った範囲が空のときだけ。
    #[test]
    fn a_span_is_empty_only_outside_the_pixel(start in -10..16_i64, end in -10..16_i64) {
        prop_assert_eq!(Six::span(start..end).is_empty(), start.max(0) >= end.min(6));
    }

    /// 写した濃さの組は、もう一度写しても変わらない。
    #[test]
    fn folding_twice_changes_nothing(levels in [0..=6_u8, 0..=6_u8, 0..=6_u8]) {
        let once = folded(levels);
        prop_assert_eq!(folded(once), once);
    }

    /// 灯りの無い像は全ての濃さが 0、全て灯る像の中の画素は 255。
    #[test]
    fn the_alphas_run_from_dark_to_full(width in 3..6_usize, rows in 1..4_usize) {
        let filled = |cell: Six| Samples { left: 0, right: i64::try_from(width).unwrap(), top: 0, width, cells: vec![cell; width.strict_mul(rows).strict_mul(5)] };
        let dark = filled(Six::default()).alphas();
        prop_assert!(dark.levels.iter().all(|levels| *levels == [0, 0, 0]));
        let full = filled(Six::ALL).alphas();
        for row in full.levels.chunks(width) {
            prop_assert!(row[1..width.strict_sub(1)].iter().all(|levels| *levels == [255, 255, 255]));
        }
    }
}

proptest! {
    #[test]
    fn toned_full_rows_match_the_alphas(cells in proptest::collection::vec(0_u8..64, 15)) {
        let image = Samples { left: 0, right: 3, top: 0, width: 3, cells: cells.into_iter().map(super::six::Six).collect() };
        prop_assert_eq!(image.toned(|counts| counts.map(|count| count.wrapping_mul(85).div_ceil(2))), image.alphas());
    }
}
