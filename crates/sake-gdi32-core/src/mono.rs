//! 白黒の装置のビットマップの画素の並びと、装置のビットマップの大きさの欄。

use sake_geom::Size;
use sake_num::host_len;
use sake_raster::color::Rgb;

/// 黒。
pub const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
/// 白。
pub const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
/// 32 ビットの画面のビット数。
pub const SCREEN_BITS: u32 = 32;

/// 装置のビットマップの画素の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cells {
    /// 画面と同じ 32 ビット。
    Screen,
    /// 白黒の 1 ビット。
    Mono,
}

/// 白黒の行を 16 ビットにそろえたバイト数。あふれは飽和。
#[must_use]
pub const fn stride(width: u32) -> u32 {
    (width.saturating_add(15) / 16).saturating_mul(2)
}

/// 装置のビットマップの BITMAP の 6 個の語 (型 0、幅、高さ、2 バイトへ揃えた行の幅、planes 1 とビット数、画素の場所 NULL)。
/// 32 ビットは行の幅が幅の 4 倍、白黒は [`stride`]。あふれは飽和。
#[must_use]
pub const fn words(size: Size<u32>, cells: Cells) -> [u32; 6] {
    let (bits, row) = match cells {
        Cells::Screen => (SCREEN_BITS, size.width.saturating_mul(4)),
        Cells::Mono => (1, stride(size.width)),
    };
    [0, size.width, size.height, row, bits << 16 | 1, 0]
}

/// 単色のブラシを白黒にする 8x8 の敷居の並び。
const BAYER: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

/// 白黒のビットマップへ塗る単色のブラシの、装置の座標に据えた 8x8 の白と黒 (行ごとの並び)。
///
/// 輝度は (赤×77 + 緑×151 + 青×28) / 256 の切り捨てで、画素 (x, y) は輝度が 4×`BAYER[y][x]` + 3 以上なら白
/// (Windows 実機 guest/devbitmap.golden の sm の列)。
#[must_use]
pub fn brush(color: Rgb) -> [Rgb; 64] {
    let weighed = |part: u8, weight: u32| u32::from(part).wrapping_mul(weight);
    let light = weighed(color.red, 77).wrapping_add(weighed(color.green, 151)).wrapping_add(weighed(color.blue, 28)) / 256;
    let mut cells = [BLACK; 64];
    for (cell, threshold) in cells.iter_mut().zip(BAYER.as_flattened()) {
        if light >= u32::from(*threshold).wrapping_mul(4).wrapping_add(3) {
            *cell = WHITE;
        }
    }
    cells
}

/// 一行の画素を 1 ビットの並びにする。ビットは MSB 先で 1 は白。`line` に入らない画素は書かない。
pub fn pack(row: &[Rgb], line: &mut [u8]) {
    for (byte, cells) in line.iter_mut().zip(row.chunks(8)) {
        for (color, bit) in cells.iter().zip(0..8u32) {
            if *color == WHITE {
                *byte |= 0x80u8.rotate_right(bit);
            }
        }
    }
}

/// 白黒のビットマップのビット列 (上の行から)。行は [`stride`] のバイト数。`pixels` は上の行から並べた画素。
#[must_use]
pub fn bits(pixels: &[Rgb], size: Size<u32>) -> Vec<u8> {
    let (width, row_bytes) = (host_len(size.width), host_len(stride(size.width)));
    let mut bytes = vec![0u8; host_len(stride(size.width).saturating_mul(size.height))];
    for (line, row) in bytes.chunks_mut(row_bytes.max(1)).zip(pixels.chunks(width.max(1))) {
        pack(row, line);
    }
    bytes
}

/// ビット列 `bytes` を画素へ展開する (行は [`stride`] のバイト数、MSB 先で 1 は白)。足りないバイトに当たる画素は変えない。
pub fn unpack(pixels: &mut [Rgb], size: Size<u32>, bytes: &[u8]) {
    let (width, row_bytes) = (host_len(size.width).max(1), host_len(stride(size.width)).max(1));
    for (row, line) in pixels.chunks_mut(width).zip(bytes.chunks(row_bytes)) {
        for (cells, byte) in row.chunks_mut(8).zip(line) {
            for (pixel, bit) in cells.iter_mut().zip(0..8u32) {
                *pixel = if byte & 0x80u8.rotate_right(bit) != 0 { WHITE } else { BLACK };
            }
        }
    }
}

/// `count` 個の画素が、大きさ `size` のビットマップをちょうど満たすか。
#[must_use]
pub fn fills(count: usize, size: Size<u32>) -> bool {
    u64::try_from(count).ok() == Some(u64::from(size.width).saturating_mul(u64::from(size.height)))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
