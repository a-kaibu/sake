//! 資源の詰めた DIB の見出し (GdipCreateBitmapFromResource、guest/gdipres.golden)。画素は元の並びのまま下の行から並ぶ。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent};

use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;

/// 読む見出しのバイト数 (BITMAPINFOHEADER と BI_BITFIELDS の 3 個のマスク)。
pub const HEAD: usize = 52;

/// 詰めた DIB の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// できる絵の色の並び。
    pub format: PixelFormat,
    /// 大きさ。
    pub size: Size<u32>,
    /// 色表の中身の、始めからのバイト位置。
    pub table_at: u32,
    /// 色表の中身の色の数。
    pub colors: u32,
    /// 色表の一つの色のバイト数。
    pub entry: u32,
    /// 画素の、始めからのバイト位置。
    pub bits_at: u32,
}

/// 見出しの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dib {
    /// 絵になる並び。
    Loaded(Layout),
    /// Windows が InvalidParameter にする中身。
    Invalid,
    /// Windows で測っていない中身。
    Unmeasured,
}

/// `at` からの 32 ビット。
fn word(head: &[u8; HEAD], at: usize) -> u32 {
    head.get(at..).and_then(|rest| rest.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes)).absent_default(Absent::PastEnd)
}

/// `at` からの 16 ビット。
fn half(head: &[u8; HEAD], at: usize) -> u16 {
    head.get(at..).and_then(|rest| rest.first_chunk::<2>()).map(|bytes| u16::from_le_bytes(*bytes)).absent_default(Absent::PastEnd)
}

/// 詰めた DIB の始め `head` の並び。高さの符号は見ない (上から下の DIB も下から並ぶと読む)。
///
/// # 契約
/// - 後: 測った見出しなら並び、32 ビットの BI_BITFIELDS は `Invalid`、他は `Unmeasured` @proptest(tests::the_table_and_the_bits_follow_the_header)
#[must_use]
pub fn resource_dib(head: &[u8; HEAD]) -> Dib {
    match word(head, 0) {
        12 => core(head),
        40 => info(head),
        _ => Dib::Unmeasured,
    }
}

/// OS/2 の見出し (24 ビットだけを測った)。
fn core(head: &[u8; HEAD]) -> Dib {
    let size = Size { width: u32::from(half(head, 4)), height: u32::from(half(head, 6)) };
    if half(head, 8) != 1 || half(head, 10) != 24 || size.width == 0 || size.height == 0 {
        return Dib::Unmeasured;
    }
    Dib::Loaded(Layout { format: PixelFormat::Rgb24, size, table_at: 12, colors: 0, entry: 3, bits_at: 12 })
}

/// Windows の見出し。
fn info(head: &[u8; HEAD]) -> Dib {
    let width = word(head, 4).cast_signed();
    let height = word(head, 8).cast_signed().unsigned_abs();
    let (planes, bits, compression, used) = (half(head, 12), half(head, 14), word(head, 16), word(head, 32));
    let Ok(width) = u32::try_from(width) else { return Dib::Unmeasured };
    if planes != 1 || width == 0 || height == 0 {
        return Dib::Unmeasured;
    }
    let size = Size { width, height };
    match (compression, bits) {
        (0, 1) => indexed(size, PixelFormat::Index1, 2, used),
        (0, 4) => indexed(size, PixelFormat::Index4, 16, used),
        (0, 8) => indexed(size, PixelFormat::Index8, 256, used),
        (0, 16) => direct(size, PixelFormat::Rgb555, used, 40),
        (0, 24) => direct(size, PixelFormat::Rgb24, used, 40),
        (0, 32) => direct(size, PixelFormat::Rgb32, used, 40),
        (3, 16) if [word(head, 40), word(head, 44), word(head, 48)] == [0xf800, 0x07e0, 0x001f] => direct(size, PixelFormat::Rgb565, used, 52),
        (3, 32) if [word(head, 40), word(head, 44), word(head, 48)] == [0x00ff_0000, 0x0000_ff00, 0x0000_00ff] => Dib::Invalid,
        _ => Dib::Unmeasured,
    }
}

/// 色表の中身 `table` (青・緑・赤・空きの 4 バイトずつ) の絵の色表。索引の並びでは、足りない色を黒にして全ての番号の分を持つ。
///
/// # 契約
/// - 後: 索引でない並びは色が無い @proptest(tests::missing_colors_are_black)
#[must_use]
pub fn resource_palette(format: PixelFormat, table: &[u8]) -> Palette {
    if !format.indexed() {
        return Palette::default();
    }
    let given = table.as_chunks::<4>().0.iter().map(|&[blue, green, red, _]| u32::from_le_bytes([blue, green, red, 0xff]));
    let every = match format.bits() {
        1 => 2,
        4 => 16,
        _ => 256,
    };
    Palette { flags: 0, colors: given.chain(std::iter::repeat(0xff00_0000)).take(every).collect() }
}

/// 色表を持つ並び。色の数が 0 なら `most`。
const fn indexed(size: Size<u32>, format: PixelFormat, most: u32, used: u32) -> Dib {
    let colors = if used == 0 { most } else { used };
    if colors > most {
        return Dib::Unmeasured;
    }
    let bits_at = colors.saturating_mul(4).saturating_add(40);
    Dib::Loaded(Layout { format, size, table_at: 40, colors, entry: 4, bits_at })
}

/// 色表を持たない並び。画素は `bits_at` から。
const fn direct(size: Size<u32>, format: PixelFormat, used: u32, bits_at: u32) -> Dib {
    if used != 0 {
        return Dib::Unmeasured;
    }
    Dib::Loaded(Layout { format, size, table_at: bits_at, colors: 0, entry: 4, bits_at })
}

#[cfg(test)]
mod tests;
