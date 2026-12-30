//! DIB の GetObject が DIBSECTION で答える残り。

use sake_raster::pixels::Masks;

use crate::surface::Depth;

#[cfg(kani)]
mod proofs;

/// BI_RGB・BI_BITFIELDS。
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

/// DIB の画素の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stored {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 一行のバイト数。
    pub stride: u32,
}

/// 4・8 ビットでない DIB の DIBSECTION の、BITMAP より後の 15 語。
///
/// BITMAPINFOHEADER (大きさ 40、幅、正の高さ、planes 1 とビット数、
/// 圧縮、行の幅と高さの積、解像度 0、色の数と重要な色の数 (どちらも 1 ビットは 2、色表の無いものは 0。1 ビットは Windows 実機
/// guest/bufwindow.golden の mono、作るときの色の数を写さない))、dsBitfields、dshSection (NULL)、dsOffset (0)。16 ビットは
/// BI_RGB で作っても BI_BITFIELDS とそのマスクで答える (Windows 実機 guest/dibpal.golden: 作るときの解像度と重要な色の数は
/// 写さない)。
///
/// # 契約
/// - 拒む: 4 ビットと 8 ビット (色の数の答えを測っていない) なら `None` @kani(gdi_dib_section_rest)
/// - 後: 上の 15 語 @test(sake::guests dibpal::the_default_host_matches_windows) @kani(gdi_dib_section_rest)
#[must_use]
pub fn dib_section_rest(depth: Depth, Stored { width, height, stride }: Stored) -> Option<[u32; 15]> {
    let (compression, fields, used) = match depth {
        Depth::Indexed4 | Depth::Indexed8 => return None,
        Depth::Indexed1 => (BI_RGB, [0, 0, 0], 2),
        Depth::Rgb555 => (BI_BITFIELDS, Masks::RGB555.words(), 0),
        Depth::Rgb565 => (BI_BITFIELDS, Masks::RGB565.words(), 0),
        Depth::Rgb24 | Depth::Rgb32 => (BI_RGB, [0, 0, 0], 0),
    };
    let [red, green, blue] = fields;
    Some([40, width, height, planes_and_bits(depth), compression, stride.wrapping_mul(height), 0, 0, used, used, red, green, blue, 0, 0])
}

/// BITMAPINFOHEADER の planes (1) とビット数の語。
///
/// # 契約
/// - 後: 下の 16 ビットが 1、上がビット数 @kani(gdi_dib_section_rest)
#[must_use]
pub fn planes_and_bits(depth: Depth) -> u32 {
    u32::from(depth.bits()) << 16 | 1
}
