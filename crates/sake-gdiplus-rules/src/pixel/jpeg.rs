//! GDI+ の JPEG の符号化器 (guest/gdipjpg.golden)。ファイルは [`sake_image::jpeg_write`] の書くもの (WIC のエンコーダーと同じ) と同じ。

use sake_geom::Size;
use sake_image::jpeg_write::{self, Custom, Header, Pixels, Sampling, density};
use sake_vector::real::Real;

use crate::pixel::convert::color_of;
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;
use crate::pixel::spot::pixel;

pub use sake_image::jpeg_write::Quality;

#[cfg(test)]
mod tests;

/// 並び `format` の幅 `width` の行 `source` を、青・緑・赤の行にする。不透明度は捨てる。測っていない並びなら `None`。
///
/// # 契約
/// - 後: 幅の 3 倍の長さ @proptest(sake_gdiplus_rules::pixel::jpeg::tests::a_row_has_three_bytes_a_pixel)
#[must_use]
pub fn row(format: PixelFormat, source: &[u8], width: u32) -> Option<Vec<u8>> {
    let width_at = usize::try_from(width).ok()?;
    match format {
        PixelFormat::Rgb24 => source.get(..width_at.checked_mul(3)?).map(<[u8]>::to_vec),
        PixelFormat::Rgb32 | PixelFormat::Argb32 | PixelFormat::Pargb32 => {
            Some(source.get(..width_at.checked_mul(4)?)?.as_chunks::<4>().0.iter().flat_map(|&[blue, green, red, _]| [blue, green, red]).collect())
        }
        PixelFormat::Rgb555 | PixelFormat::Rgb565 | PixelFormat::Argb1555 => {
            let palette = Palette::default();
            let mut out = Vec::with_capacity(width_at.saturating_mul(3));
            for x in 0..width {
                let [blue, green, red, _] = color_of(format, pixel(format, source, x)?, &palette)?;
                out.extend([blue, green, red]);
            }
            Some(out)
        }
        PixelFormat::Undefined | PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8 | PixelFormat::Gray16 | PixelFormat::Rgb48 | PixelFormat::Argb64
        | PixelFormat::Pargb64 | PixelFormat::Cmyk32 => None,
    }
}

/// 大きさが `size` で横と縦の dpi が `dpi` の、行 `rows` (上から詰めた青・緑・赤) のファイル。書けなければ `None`。
///
/// # 契約
/// - 後: 幅と高さが `size` の JPEG @proptest(sake_gdiplus_rules::pixel::jpeg::tests::a_file_starts_and_ends_as_a_jpeg)
#[must_use]
pub fn file(size: Size<u32>, dpi: [Real; 2], quality: Quality, rows: &[u8]) -> Option<Vec<u8>> {
    let [across, down] = dpi.map(|dpi| density(f64::from(f32::from_bits(dpi.bits()))));
    let header = Header { width: size.width, height: size.height, pixels: Pixels::Bgr, jfif: Some([across?, down?]), quality, sampling: Sampling::Quarter };
    jpeg_write::file(&header, &Custom::default(), rows).ok()
}

/// 符号化器の引数の一つの意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// 画質。値を読む。
    Quality,
    /// 知らない引数。画質は既定。
    Default,
    /// InvalidParameter。
    Invalid,
    /// 測っていない引数。
    Unmeasured,
}

/// 引数の見出し。
#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    /// 引数の GUID。
    pub id: [u8; 16],
    /// 値の数。
    pub number: u32,
    /// 値の型。
    pub kind: u32,
}

/// GUID の欄を並べた 16 バイト。
const fn guid(first: u32, second: u16, third: u16, last: [u8; 8]) -> [u8; 16] {
    let ([a, b, c, d], [e, f], [g, h]) = (first.to_le_bytes(), second.to_le_bytes(), third.to_le_bytes());
    let [i, j, k, l, m, n, o, p] = last;
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// 画質の引数の GUID。
const QUALITY: [u8; 16] = guid(0x1d5b_e4b5, 0xfa4a, 0x452d, [0x9c, 0xdd, 0x5d, 0xb3, 0x51, 0x05, 0xe7, 0xeb]);

/// GDI+ の知る、画質の他の引数の GUID。
const OTHERS: [[u8; 16]; 10] = [
    guid(0x8d0e_b2d1, 0xa58e, 0x4ea8, [0xaa, 0x14, 0x10, 0x80, 0x74, 0xb7, 0xb6, 0xf9]),
    guid(0xedb3_3bce, 0x0266, 0x4a77, [0xb9, 0x04, 0x27, 0x21, 0x60, 0x99, 0xe7, 0x17]),
    guid(0xf2e4_55dc, 0x09b3, 0x4316, [0x82, 0x60, 0x67, 0x6a, 0xda, 0x32, 0x48, 0x1c]),
    guid(0xe09d_739d, 0xccd4, 0x44ee, [0x8e, 0xba, 0x3f, 0xbf, 0x8b, 0xe4, 0xfc, 0x58]),
    guid(0x6608_7055, 0xad66, 0x4c7c, [0x9a, 0x18, 0x38, 0xa2, 0x31, 0x0b, 0x83, 0x37]),
    guid(0x2922_66fc, 0xac40, 0x47bf, [0x8c, 0xfc, 0xa8, 0x5b, 0x89, 0xa6, 0x55, 0xde]),
    guid(0x3a4e_2661, 0x3109, 0x4e56, [0x85, 0x36, 0x42, 0xc1, 0x56, 0xe7, 0xdc, 0xfa]),
    guid(0x24d1_8c76, 0x814a, 0x41a4, [0xbf, 0x53, 0x1c, 0x21, 0x9c, 0xcc, 0xf7, 0x97]),
    guid(0x6d42_c53a, 0x229a, 0x4825, [0x8b, 0xb7, 0x5c, 0x99, 0xe2, 0xb9, 0xa8, 0xb8]),
    guid(0xa219_bbc9, 0x0a9d, 0x4005, [0xa3, 0xee, 0x3a, 0x42, 0x1b, 0x8b, 0xb0, 0x6c]),
];

/// 引数の見出し `heading` の意味 (guest/gdipjpg.golden: 画質は Long の値一つだけ)。
///
/// # 契約
/// - 後: 画質は、値が一つの Long のときだけ [`Entry::Quality`] @proptest(sake_gdiplus_rules::pixel::jpeg::tests::only_one_long_is_a_quality)
#[must_use]
pub fn entry(Parameter { id, number, kind }: Parameter) -> Entry {
    let long = number == 1 && kind == 4;
    match (id == QUALITY, long) {
        (true, true) => Entry::Quality,
        (true, false) => Entry::Invalid,
        (false, true) if !OTHERS.contains(&id) => Entry::Default,
        (false, _) => Entry::Unmeasured,
    }
}
