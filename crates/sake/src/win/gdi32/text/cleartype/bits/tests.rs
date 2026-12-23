//! 標本の像の合成と濃さ。

use super::{Samples, Six};

/// 絵 (左が最初の標本) の標本。
fn six(picture: &str) -> Six {
    picture.bytes().zip(0i64..).filter(|(mark, _)| *mark == b'#').map(|(_, at)| Six::span(at, at.saturating_add(1))).fold(Six::default(), Six::or)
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
    let smeared = samples(5, &["...#.. ...... #..... ...... ......"]).bold(1, 0);
    assert_eq!(smeared, samples(5, &["...#.. ...#.. #..... #..... ......"]));
    let filled = samples(5, &["....## ##.... ...... ...... ......"]).bold(2, 0);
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
    assert_eq!(samples(1, &["......", "......", "###...", "......"]).bold(0, 2), samples(1, &["###...", "###...", "###...", "......"]));
}

#[test]
fn a_full_pixel_colors_its_neighbours() {
    let full = ["...... ...... ###### ...... ......"; 5];
    let image = samples(5, &full).levels().unwrap();
    // 赤と青の窓は左右へ 2 標本ずつずれるので、左の画素の青と右の画素の赤に 2/6 が乗り、この画素の赤と青は 4/6。
    assert_eq!(image.lit(), [((1, 0), [0, 0, 2]), ((2, 0), [4, 6, 4]), ((3, 0), [2, 0, 0])]);
    assert_eq!(image.columns(), (0, 5));
}

#[test]
fn levels_without_a_measurement_are_refused() {
    // 緑だけが 2 と赤と青の片側が 1 の組 (0, 2, 1): 右寄りの標本が中の組と右の組に分かれる。
    assert_eq!(super::folded([0, 2, 1]), None);
    assert_eq!(super::folded([5, 4, 6]), Some([4, 4, 6]));
    assert_eq!(super::folded([3, 3, 3]), Some([3, 3, 3]));
}
