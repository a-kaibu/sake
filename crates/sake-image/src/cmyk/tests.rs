//! CMYK の変換の試験。

use super::{Inking, Inks, Spot, TABLES, Tables};

/// 測った表は、並びの順に余り無く分かれる。
#[test]
fn ink_tables_are_whole() {
    let tables = Tables::new();
    let parts = [
        (tables.inks, 1024),
        (tables.to_lab, 9 * 9 * 9 * 9 * 3),
        (tables.luminance, 432),
        (tables.encode, 1024),
        (tables.decode, 256),
        (tables.lightness, 432),
        (tables.labs, 768),
        (tables.to_ink, 17 * 17 * 17 * 4),
    ];
    assert!(parts.iter().all(|(part, length)| part.len() == *length));
    assert_eq!(parts.iter().map(|(_, length)| length * 2).sum::<usize>(), TABLES.len());
    assert_eq!((super::word(tables.encode, 0), super::word(tables.encode, 1024)), (0, 0));
}

/// 点を囲む頂点の重みは全体の 1 を分け、格子の点の上なら一つの頂点が全てを持つ。
#[test]
fn corners_share_one_whole() {
    for part in [[0, 0, 0], [1, 2, 3], [7, 7, 0], [15, 1, 15]] {
        let corners = Spot { cell: [1, 2, 3], part, one: 16, top: 3 }.corners();
        assert_eq!((corners.len(), corners.iter().map(|corner| corner.1).sum::<u64>()), (4, 16));
        assert_eq!(corners[0], (16 + 2 * 4 + 3, 16 - part.iter().max().unwrap()));
        // 上限の成分は進まない。
        assert!(corners.iter().all(|corner| corner.0 & 3 == 3));
    }
}

/// guest/wiccmyk.golden の `title` の変換の、初めの写しの答え。
fn measured(title: &str) -> Vec<u8> {
    let golden = include_str!("../../../../guest/wiccmyk.golden");
    let mut lines = golden.lines().map(str::trim).skip_while(|line| *line != title).skip_while(|line| !line.starts_with("is="));
    let mut text = lines.next().unwrap()[3..].to_owned();
    for more in lines.map_while(|line| line.strip_prefix('=')) {
        text.push_str(more);
    }
    crate::file::tests::bytes(&text)
}

/// 測定用のゲストの乱数の画素の、両方向の色が Windows の答えと同じ。
#[test]
fn inks_match_the_measured_colors() {
    let mut seed = 11_u32;
    let mut next = || {
        seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        seed >> 16
    };
    let pixels: Vec<[u8; 4]> = (0..256).map(|_| (next() | next() << 16).to_le_bytes()).collect();
    // 二行 16 列で、行は 32 画素ごと。
    let shown = |at: usize| pixels[at / 16 * 32 + at % 16];
    let (inks, inking) = (Inks::new(), Inking::new());
    let (colors, spots) = (measured("convert cmyk bgra"), measured("convert bgra cmyk"));
    assert_eq!((colors.len(), spots.len()), (128, 128));
    for at in 0..32 {
        assert_eq!(inks.pixel(shown(at)), colors[at * 4..at * 4 + 4], "{at}");
        assert_eq!(inking.pixel(shown(at)), spots[at * 4..at * 4 + 4], "{at}");
    }
}
