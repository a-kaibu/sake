//! グラデーションの色の足し込みを、直接の色の面の画素にする。

use crate::color::Rgb;
use crate::geom::Point;
use sake_num::{Absent, OrAbsent as _};

use super::Sum;
use crate::gdi::colormap::Colormap;

/// 番号の色の面の網かけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dither {
    /// 各色を 0・128・255 の 3 段にする (4 ビットと 8 ビット)。
    Cube3,
    /// 各色を 51 刻みの 6 段にする (中間調のパレットを選んだ DC の 8 ビット)。
    Cube6,
    /// 各色を 0 か 255 にする (1 ビット)。
    Bilevel,
}

/// 画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink<'a> {
    /// 32 ビット、青・緑・赤・アルファ。
    Bgra32,
    /// 24 ビット、青・緑・赤。
    Bgr24,
    /// 16 ビット、5-5-5。
    Rgb555,
    /// 16 ビット、5-6-5。
    Rgb565,
    /// 色表の番号。色表の逆引きの表と網かけ。
    Indexed(&'a Colormap, Dither),
}

/// 16 ビットの面の 4x4 の並びのしきい値 (16 分の 1 の単位)。行は `y & 3`、列は `x & 3`。
const BAYER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

impl Ink<'_> {
    /// 面の画素 `at` に書く生の値。
    ///
    /// 32 と 24 ビットは各色の上の 8 ビット。16 ビットは色の位置のしきい値を足してから、5 か 6 ビットに切り捨てる。
    /// しきい値は面の左上を起点にする。番号の色の面は、3 色に同じしきい値を足して段にしたますの番号。
    /// 逆引きの表に書かれないますは `None` (Windows はその番号を前のメモリの内容にする)。
    ///
    /// # 契約
    /// - 後: 上の通り。16 ビットの各色は面の色の最大を超えない @test(a_pixel_takes_the_top_bytes) @test(sixteen_bit_inks_dither_by_position) @test(indexed_inks_share_one_threshold) @kani(gdi_gradient_ink)
    #[must_use]
    pub fn encode(self, sum: Sum, at: Point<i64>) -> Option<u32> {
        let bytes = sum.map(|value| {
            let [top, ..] = value.to_be_bytes();
            top
        });
        let raw = match self {
            Ink::Indexed(map, dither) => {
                let [blue, green, red, _] = bytes;
                return map.get(dither.levels(Rgb { red, green, blue }, at)).map(u32::from);
            }
            Ink::Bgra32 => u32::from_le_bytes(bytes),
            Ink::Bgr24 => {
                let [blue, green, red, _] = bytes;
                u32::from_le_bytes([blue, green, red, 0])
            }
            Ink::Rgb555 => dithered(sum, at, 5),
            Ink::Rgb565 => dithered(sum, at, 6),
        };
        Some(raw)
    }
}

impl Dither {
    /// 位置 `at` で段にした色の、5 ビットのますの座標。
    fn levels(self, Rgb { red, green, blue }: Rgb, at: Point<i64>) -> Rgb {
        let place = |at: i64| {
            let [low, ..] = at.to_le_bytes();
            usize::from(low & 15)
        };
        let table = if self == Dither::Cube6 { &SIXFOLD } else { &THREEFOLD };
        let threshold = table.get(place(at.y)).and_then(|row| row.get(place(at.x))).copied().absent(Absent::PastEnd, 0);
        let [red, green, blue] = [red, green, blue].map(|value| {
            let value = u16::from(value);
            match self {
                Dither::Cube3 => match value.saturating_add(threshold) {
                    0..=127 => 0,
                    128..=254 => 16,
                    _ => 31,
                },
                // 0・51・102・153・204・255 の上の 5 ビット。
                Dither::Cube6 => match value.saturating_add(threshold) / 51 {
                    0 => 0,
                    1 => 6,
                    2 => 12,
                    3 => 19,
                    4 => 25,
                    _ => 31,
                },
                Dither::Bilevel => {
                    if value.saturating_add(threshold.saturating_mul(2)) >= 255 {
                        31
                    } else {
                        0
                    }
                }
            }
        });
        Rgb { red, green, blue }
    }
}

/// 3 段と 2 段の網かけのしきい値。行は `y & 15`、列は `x & 15` (win32kfull の表のまま)。
const THREEFOLD: [[u16; 16]; 16] = [
    [8, 72, 24, 88, 12, 76, 28, 92, 9, 73, 25, 89, 13, 77, 29, 93],
    [104, 40, 120, 56, 108, 44, 124, 60, 105, 41, 121, 57, 109, 45, 125, 61],
    [16, 80, 0, 64, 20, 84, 4, 68, 17, 81, 1, 65, 21, 85, 5, 69],
    [112, 48, 96, 32, 116, 52, 100, 36, 113, 49, 97, 33, 117, 53, 101, 37],
    [14, 78, 30, 94, 10, 74, 26, 90, 15, 79, 31, 95, 11, 75, 27, 91],
    [110, 46, 126, 62, 106, 42, 122, 58, 111, 47, 126, 63, 107, 43, 123, 59],
    [22, 86, 6, 70, 18, 82, 2, 66, 23, 87, 7, 71, 19, 83, 3, 67],
    [118, 54, 102, 38, 114, 50, 98, 34, 119, 55, 103, 39, 115, 51, 99, 35],
    [9, 73, 25, 89, 13, 77, 29, 93, 8, 72, 24, 88, 12, 76, 28, 92],
    [105, 41, 121, 57, 109, 45, 125, 61, 104, 40, 120, 56, 108, 44, 124, 60],
    [17, 81, 1, 65, 21, 85, 5, 69, 16, 80, 0, 64, 20, 84, 4, 68],
    [113, 49, 97, 33, 117, 53, 101, 37, 112, 48, 96, 32, 116, 52, 100, 36],
    [15, 79, 31, 95, 11, 75, 27, 91, 14, 78, 30, 94, 10, 74, 26, 90],
    [111, 47, 126, 63, 107, 43, 123, 59, 110, 46, 126, 62, 106, 42, 122, 58],
    [23, 87, 7, 71, 19, 83, 3, 67, 22, 86, 6, 70, 18, 82, 2, 66],
    [119, 55, 103, 39, 115, 51, 99, 35, 118, 54, 102, 38, 114, 50, 98, 34],
];

/// 6 段の網かけのしきい値。
const SIXFOLD: [[u16; 16]; 16] = [
    [3, 28, 9, 35, 4, 30, 11, 36, 3, 29, 10, 35, 5, 30, 11, 37],
    [41, 16, 48, 22, 43, 17, 49, 24, 42, 16, 48, 22, 43, 18, 50, 24],
    [6, 32, 0, 25, 8, 33, 1, 27, 6, 32, 0, 26, 8, 34, 2, 27],
    [44, 19, 38, 12, 46, 20, 40, 14, 45, 19, 38, 13, 46, 21, 40, 14],
    [5, 31, 12, 37, 4, 29, 10, 36, 6, 31, 12, 38, 4, 30, 10, 36],
    [44, 18, 50, 24, 42, 16, 48, 23, 44, 18, 50, 25, 42, 17, 49, 23],
    [8, 34, 2, 28, 7, 32, 0, 26, 9, 34, 2, 28, 7, 33, 1, 26],
    [47, 21, 40, 15, 45, 20, 39, 13, 47, 22, 41, 15, 46, 20, 39, 14],
    [3, 29, 9, 35, 5, 30, 11, 37, 3, 28, 9, 35, 4, 30, 11, 36],
    [41, 16, 48, 22, 43, 17, 49, 24, 41, 15, 47, 22, 43, 17, 49, 23],
    [6, 32, 0, 25, 8, 33, 1, 27, 6, 31, 0, 25, 7, 33, 1, 27],
    [45, 19, 38, 13, 46, 21, 40, 14, 44, 19, 38, 12, 46, 20, 39, 14],
    [5, 31, 12, 37, 4, 29, 10, 36, 5, 31, 11, 37, 3, 29, 10, 35],
    [44, 18, 50, 25, 42, 17, 49, 23, 43, 18, 50, 24, 42, 16, 48, 23],
    [9, 34, 2, 28, 7, 33, 1, 26, 8, 34, 2, 27, 7, 32, 0, 26],
    [47, 21, 41, 15, 45, 20, 39, 13, 47, 21, 40, 15, 45, 19, 39, 13],
];

/// 緑が `green` ビットの 16 ビットの画素。赤と青は 5 ビット。
fn dithered([blue, green_sum, red, _]: Sum, at: Point<i64>, green: u32) -> u32 {
    let place = |at: i64| {
        let [low, ..] = at.to_le_bytes();
        usize::from(low & 3)
    };
    let threshold = BAYER.get(place(at.y)).and_then(|row| row.get(place(at.x))).copied().absent(Absent::PastEnd, 0) << 12;
    let level = |sum: u64, bits: u32| {
        let [a, b, c, d, ..] = sum.to_be_bytes();
        // 下の 16 ビットを端数にした、`bits` ビットの段。
        let fine = u32::from_be_bytes([a, b, c, d]) >> 16_u32.saturating_sub(bits);
        let most = u32::MAX >> 32_u32.saturating_sub(bits);
        (fine.saturating_add(threshold) >> 16).min(most)
    };
    level(red, 5) << green.saturating_add(5) | level(green_sum, green) << 5 | level(blue, 5)
}
