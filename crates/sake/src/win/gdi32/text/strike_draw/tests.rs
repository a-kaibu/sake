//! 行の文字の像の重ね方。

use super::Mask;
use crate::run::MachineFont;
use crate::win::gdi32::text::font::Font;
use crate::win::gdi32::text::system::{Line, SystemFace, load, strike_line};

/// msgothic.ttc の面 `face` の 12 画素で並べた行。
fn line(face: usize, text: &str) -> Line {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let machine: Vec<MachineFont<'_>> = fonts.iter().map(|(name, bytes)| MachineFont { name, bytes }).collect();
    let files = load(&machine).unwrap();
    let codes: Vec<u32> = text.chars().map(u32::from).collect();
    strike_line(&files, SystemFace { file: 0, face }, &Font::stock_font([12, 0, 0, 0, 400, 0x8000_0000, 0], [0; 32]), &codes).unwrap()
}

#[test]
fn the_mask_joins_the_glyph_boxes() {
    let line = line(0, "OK");
    assert_eq!((line.width, line.height, line.ascent), (12, 12, 10));
    let mask = Mask::of(&line).unwrap();
    let rows: Vec<String> = (0..mask.height).map(|y| (0..mask.width).map(|x| if mask.lit(x, y) { '#' } else { '.' }).collect()).collect();
    // 起動の設定の窓の押しボタンの文字 (Windows 実機 guest/bootdlg.golden の行 0x58 からの OK)。
    let expected = [
        "............",
        ".###..#..#..",
        "#...#.#..#..",
        "#...#.#.#...",
        "#...#.#.#...",
        "#...#.##....",
        "#...#.#.#...",
        "#...#.#.#...",
        "#...#.#..#..",
        ".###..#..#..",
        "............",
        "............",
    ];
    assert_eq!(rows, expected);
    assert!(!mask.lit(-1, 0) && !mask.lit(0, mask.height));
    assert!(Mask::of(&self::line(0, "")).is_none());
}
