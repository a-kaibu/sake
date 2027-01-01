//! `GdipSaveImageToFile` の BMP の符号化器が書くファイル。測った出力は guest/gdipsave.golden。
//!
//! - 情報は BITMAPINFOHEADER で、行は下から並べ、行の幅は 4 バイトの倍数。biSizeImage は 0、解像度は dpi を 1 メートルあたりの画素の数に丸める。
//! - 32・24・16 ビットの色と番号の絵、64bppARGB は、持っている画素をそのまま書く。行の終わりの余りも持っているバイトのまま。
//! - 16bppRGB565 は色の覆いを三つ持つ BI_BITFIELDS で書く。16bppARGB1555 は不透明度を捨てた 24bpp に直す。行に余りが出る幅では、
//!   余りの中身が決まらないので測っていないものにする。
//! - 番号の絵はパレットの色を全て並べ、biClrUsed と biClrImportant はその数。

use sake_num::Clamped;
use sake_vector::real::Real;

use crate::pixel::convert::{Color, color_of};
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;
use crate::pixel::spot::pixel;

/// BITMAPFILEHEADER と BITMAPINFOHEADER の大きさ。
const HEADERS: u32 = 54;
/// BI_BITFIELDS。
const BITFIELDS: u32 = 3;
/// RGB565 の赤・緑・青の覆い。
const MASKS_565: [u32; 3] = [0xf800, 0x07e0, 0x001f];

/// 絵の行をファイルの行にする仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    /// 持っているバイトをそのまま書く。
    Kept,
    /// ARGB1555 を 24bpp に直す。
    Dropped,
}

/// 絵の保存の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saving {
    /// 1 画素 `bits` ビットで書く。
    Written {
        /// ファイルの 1 画素のビット数。
        bits: u32,
        /// 行の直し方。
        rows: Rows,
    },
    /// ファイルを空のまま残して GenericError (16bppGrayScale)。
    Failed,
    /// 測っていない。
    Unmeasured,
}

/// 色の並び `format`、幅 `width` の絵の保存の仕方。
#[must_use]
pub const fn saving(format: PixelFormat, width: u32) -> Saving {
    let kept = Saving::Written { bits: format.bits(), rows: Rows::Kept };
    match format {
        PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 | PixelFormat::Rgb555 | PixelFormat::Rgb565 | PixelFormat::Rgb24 | PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32 | PixelFormat::Argb64 => kept,
        PixelFormat::Argb1555 if width.is_multiple_of(4) => Saving::Written { bits: 24, rows: Rows::Dropped },
        PixelFormat::Gray16 => Saving::Failed,
        PixelFormat::Argb1555 | PixelFormat::Rgb48 | PixelFormat::Pargb64 | PixelFormat::Cmyk32 | PixelFormat::Undefined => Saving::Unmeasured,
    }
}

/// 行の画素。
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// 画素の数。
    pub width: u32,
    /// 1 画素のビット数。
    pub bits: u32,
}

/// 行 `row` の、4 バイトの倍数にした幅。32 ビットを超えれば `None`。
#[must_use]
pub fn row_bytes(Row { width, bits }: Row) -> Option<u32> {
    let words = u64::from(width).saturating_mul(u64::from(bits)).div_ceil(32);
    u32::try_from(words.saturating_mul(4)).ok()
}

/// 1 インチあたり `dpi` 画素の、1 メートルあたりの画素の数。
#[must_use]
pub fn per_meter(dpi: Real) -> u32 {
    u32::clamped((dpi * Real::of(10000.0) / Real::of(254.0)).nearest())
}

/// ARGB1555 の行 `row` の始めの `width` 画素を、24bpp の行にする。画素が足りなければ `None`。
#[must_use]
pub fn dropped_row(row: &[u8], width: u32) -> Option<Vec<u8>> {
    let palette = Palette::of(PixelFormat::Argb1555);
    let mut written = Vec::new();
    for x in 0..width {
        let [blue, green, red, _]: Color = color_of(PixelFormat::Argb1555, pixel(PixelFormat::Argb1555, row, x)?, &palette)?;
        written.extend([blue, green, red]);
    }
    Some(written)
}

/// 書くファイルの頭。
#[derive(Clone, Copy, Debug)]
pub struct Heading<'a> {
    /// 幅と高さ。
    pub size: (u32, u32),
    /// 1 画素のビット数。
    pub bits: u32,
    /// 元の絵の色の並び。
    pub format: PixelFormat,
    /// パレットの色 (番号の絵)。
    pub colors: &'a [Color],
    /// 横と縦の dpi。
    pub dpi: [Real; 2],
    /// 全ての行のバイト数。
    pub pixels: u32,
}

/// 画素の前に書くバイト。ファイルの大きさが 32 ビットを超えれば `None`。
///
/// # 契約
/// - 後: ファイルの大きさは返すバイトの数と `pixels` の和 @test(sake_gdiplus_rules::pixel::bmp::tests::the_header_tells_the_size_of_the_file)
#[must_use]
pub fn header(heading: &Heading<'_>) -> Option<Vec<u8>> {
    let (compression, masks): (u32, &[u32]) = if heading.format == PixelFormat::Rgb565 { (BITFIELDS, &MASKS_565) } else { (0, &[]) };
    let colors = if heading.format.indexed() { heading.colors } else { &[] };
    let used = u32::try_from(colors.len()).ok()?;
    let table = u32::try_from(masks.len()).ok()?.checked_add(used)?.checked_mul(4)?;
    let offset = HEADERS.checked_add(table)?;
    let total = offset.checked_add(heading.pixels)?;
    let mut bytes = Vec::from(*b"BM");
    bytes.extend(total.to_le_bytes());
    bytes.extend(0_u32.to_le_bytes());
    for word in [offset, 40, heading.size.0, heading.size.1] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(u16::try_from(heading.bits).ok()?.to_le_bytes());
    let [across, down] = heading.dpi;
    for word in [compression, 0, per_meter(across), per_meter(down), used, used] {
        bytes.extend(word.to_le_bytes());
    }
    for mask in masks {
        bytes.extend(mask.to_le_bytes());
    }
    for color in colors {
        bytes.extend(color);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests;
