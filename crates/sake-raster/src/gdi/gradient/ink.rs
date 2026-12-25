//! グラデーションの色の足し込みを、直接の色の面の画素にする。

use super::Sum;

/// 画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// 32 ビット、青・緑・赤・アルファ。
    Bgra32,
    /// 24 ビット、青・緑・赤。
    Bgr24,
    /// 16 ビット、5-5-5。
    Rgb555,
    /// 16 ビット、5-6-5。
    Rgb565,
}

/// 16 ビットの面の 4x4 の並びのしきい値 (16 分の 1 の単位)。行は `y & 3`、列は `x & 3`。
const BAYER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

impl Ink {
    /// 面の画素 (`x`, `y`) に書く生の値。
    ///
    /// 32 と 24 ビットは各色の上の 8 ビット。16 ビットは色の位置のしきい値を足してから、5 か 6 ビットに切り捨てる。
    /// しきい値は面の左上を起点にする。
    ///
    /// # 契約
    /// - 後: 上の通り。16 ビットの各色は面の色の最大を超えない @test(a_pixel_takes_the_top_bytes) @test(sixteen_bit_inks_dither_by_position) @kani(gdi_gradient_ink)
    #[must_use]
    pub fn encode(self, sum: Sum, x: i64, y: i64) -> u32 {
        let bytes = sum.map(|value| {
            let [top, ..] = value.to_be_bytes();
            top
        });
        match self {
            Ink::Bgra32 => u32::from_le_bytes(bytes),
            Ink::Bgr24 => {
                let [blue, green, red, _] = bytes;
                u32::from_le_bytes([blue, green, red, 0])
            }
            Ink::Rgb555 => dithered(sum, x, y, 5),
            Ink::Rgb565 => dithered(sum, x, y, 6),
        }
    }
}

/// 緑が `green` ビットの 16 ビットの画素。赤と青は 5 ビット。
fn dithered([blue, green_sum, red, _]: Sum, x: i64, y: i64, green: u32) -> u32 {
    let place = |at: i64| {
        let [low, ..] = at.to_le_bytes();
        usize::from(low & 3)
    };
    let threshold = BAYER.get(place(y)).and_then(|row| row.get(place(x))).copied().unwrap_or(0) << 12;
    let level = |sum: u64, bits: u32| {
        let [a, b, c, d, ..] = sum.to_be_bytes();
        // 下の 16 ビットを端数にした、`bits` ビットの段。
        let fine = u32::from_be_bytes([a, b, c, d]) >> 16_u32.saturating_sub(bits);
        let most = u32::MAX >> 32_u32.saturating_sub(bits);
        (fine.saturating_add(threshold) >> 16).min(most)
    };
    level(red, 5) << green.saturating_add(5) | level(green_sum, green) << 5 | level(blue, 5)
}
