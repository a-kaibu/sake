//! 画像の並びの画素の色の計算。

use sake_num::Clamped;
use sake_raster::color::Rgb;

/// 画素の上の 8 ビット。
pub const TOP: u32 = 0xFF00_0000;

/// 背景の色が無い印。
pub const CLR_NONE: u32 = 0xFFFF_FFFF;

/// 帯の、透ける画素の色 (背景の色。無ければ黒)。
///
/// # 契約
/// - 後: 背景の色の下の 24 ビットの色。CLR_NONE なら黒 @kani(imagelist_under) @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はどの値でも (上のバイトは見ない)
#[must_use]
pub const fn under(background: u32) -> Rgb {
    if background == CLR_NONE {
        return Rgb { red: 0, green: 0, blue: 0 };
    }
    let [red, green, blue, _] = background.to_le_bytes();
    Rgb { red, green, blue }
}

/// 枠の中の位置 (`x`, `y`) の画素 `image` (帯の外は `None`) に前の色 `fore` を混ぜた値。`veiled` はマスクが白い画素。
///
/// # 契約
/// - 後: 帯の外は前の色 (上の 8 ビットは 0)。マスクが黒く、横と縦の和が偶数なら、上の 8 ビットは画像のままで前の色。他は画像のまま @kani(imagelist_speckled) @test(sake::guests imageextra::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と画素はどの値でも (ビットを替えるだけ)
#[must_use]
pub const fn speckled((x, y): (u32, u32), image: Option<u32>, veiled: bool, fore: Rgb) -> u32 {
    let color = u32::from_le_bytes([fore.blue, fore.green, fore.red, 0]);
    match image {
        None => color,
        Some(image) if !veiled && (x ^ y) & 1 == 0 => image & TOP | color,
        Some(image) => image,
    }
}

/// 上の 8 ビットを掛けた色の画素。
///
/// # 契約
/// - 後: 上の 8 ビット a に対して各色が `色 * a / 255` (切り捨て)。上の 8 ビットは変えない @kani(imagelist_icon_scaled) @test(sake::guests iconlist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどれでも (掛けて割るだけ)
#[must_use]
pub fn scaled(color: [u8; 4]) -> [u8; 4] {
    let [blue, green, red, top] = color;
    let part = |value: u8| u8::clamped(u32::from(value).saturating_mul(u32::from(top)) / 255);
    [part(blue), part(green), part(red), top]
}

#[cfg(test)]
mod tests;
