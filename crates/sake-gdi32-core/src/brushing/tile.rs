//! ビットマップの模様のブラシの模様。

use sake_save::Save;

use super::WHITE;
use crate::making::whitest;
use crate::state::{Device, Format};
use crate::surface::{Depth, Quad, to_raw, Rgb};

/// LOGBRUSH の形 `BS_PATTERN`。
pub const BS_PATTERN: u32 = 3;

/// 色の模様の画素 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Painting {
    /// 32 ビットの値 (上の 8 ビット・赤・緑・青)。
    pub words: Vec<u32>,
    /// 網かけをせずに白黒のビットマップへ塗ると白になる画素 ([`white_of`])。
    pub whites: Vec<bool>,
}

/// 模様の画素 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Cells {
    /// 白黒: 真が背景の色、偽が文字の色。
    Mono(Vec<bool>),
    /// 色。
    Color(Painting),
}

/// ビットマップの模様。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Tile {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 画素 (幅 × 高さ)。
    pub cells: Cells,
    /// 元のビットマップの形式 (装置のビットマップは白黒が 1 ビット、色が 32 ビット)。
    pub depth: Depth,
    /// LOGBRUSH の形。
    pub style: u32,
}

impl Tile {
    /// 左上が文字の色で、背景の色と交互に並ぶ 2×2 の白黒の模様。
    #[must_use]
    pub fn checker() -> Tile {
        Tile { width: 2, height: 2, cells: Cells::Mono(vec![false, true, true, false]), depth: Depth::Indexed1, style: BS_PATTERN }
    }

    /// 装置のビットマップ `device` の模様。
    ///
    /// # 契約
    /// - 後: 白黒は白の画素が真、32 ビットは上の 8 ビットを含む値 @test(sake::guests bmpmake::the_default_host_matches_windows)
    #[must_use]
    pub fn of_device(device: &Device) -> Tile {
        let (depth, cells) = match device.format {
            Format::Mono => (Depth::Indexed1, Cells::Mono(device.pixels.iter().map(|pixel| *pixel == WHITE).collect())),
            Format::Screen => {
                let words = device.every_raw();
                let white = white_of(Depth::Rgb32, &[]);
                let whites = words.iter().map(|word| Some(*word) == white).collect();
                (Depth::Rgb32, Cells::Color(Painting { words, whites }))
            }
        };
        Tile { width: device.width, height: device.height, depth, cells, style: BS_PATTERN }
    }
}

/// 形式 `depth` の画素のうち、白黒のビットマップで白になる生の値。
///
/// # 契約
/// - 拒む: 色表の番号の形式で色表が空なら `None`
/// - 後: 色表の番号の形式は [`whitest`] の番号、直の色の形式は色に使わないビットが 0 の真っ白 @test(sake::guests dibdither::the_default_host_matches_windows)
#[must_use]
pub fn white_of(depth: Depth, palette: &[Quad]) -> Option<u32> {
    if depth.masks().is_some() {
        return to_raw(WHITE, depth, &[]);
    }
    let mut table = Vec::with_capacity(palette.len());
    for quad in palette {
        table.push(quad.bytes());
    }
    if table.is_empty() { None } else { u32::try_from(whitest(&table)).ok() }
}

/// 白黒の模様の画素 `cells` を、文字の色 `text` と背景の色 `back` の色にする。
///
/// # 契約
/// - 後: 真は背景の色、偽は文字の色の、上の 8 ビットが 0 の値 @test(sake::guests bmpmake::the_default_host_matches_windows)
#[must_use]
pub fn painted(cells: &[bool], text: Rgb, back: Rgb) -> Vec<u32> {
    let word = |color: Rgb| u32::from_le_bytes([color.blue, color.green, color.red, 0]);
    cells.iter().map(|white| word(if *white { back } else { text })).collect()
}
