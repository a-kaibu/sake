//! WIC の BMP の並びと見出し。書き方は [`sake_image::bmp_write`] で、ここは画素の形式ごとの欄と、解像度の直し方。
//!
//! 全て Windows 実機 (guest/wicencbmp.golden) で測った。
//! - 行の終わりの余りには、呼び出し元の stride の中のバイトが入る (足りない分は 0)。
//! - 見出しの大きさは、まだ書いていない行も数えた全体。biSizeImage は 0。
//! - 索引の形式だけがパレットを並べ、565 は色の覆いを並べる。

use sake_image::Size;
use sake_image::bmp_write::{Info, Row, header as written, row_bytes, Alpha, v5_header};

use crate::refusal::Refusal;

use super::Pixel;

#[cfg(test)]
mod tests;

/// BI_BITFIELDS。
const BITFIELDS: u32 = 3;
/// BGR565 の覆い (赤・緑・青)。
const MASKS_565: [u32; 3] = [0xF800, 0x07E0, 0x001F];
/// 1 インチのメートル数。
const METRES_PER_INCH: f64 = 0.0254;

/// 画素の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 一行の画素のバイト数。
    pub row: u32,
    /// 余りも含めた一行のバイト数 (4 の倍数)。
    pub pitch: u32,
    /// 画素の始まり (bfOffBits)。
    pub offset: u32,
    /// 全ての行のバイト数。
    pub pixels: u32,
}

/// 大きさ `size`・形式 `pixel`・解像度 `density`・色 `colors` の BMP の、画素の前のバイトと行の並び。
///
/// # Errors
///
/// 全体が 32 ビットに収まらなければ VALUEOVERFLOW。
///
/// # 契約
/// - 後: pitch は row 以上の 4 の倍数で、前のバイトは `offset` バイト @test(a_layout_adds_up)
pub fn headed(size: Size, pixel: Pixel, (density, heading): ([u32; 2], Heading), colors: &[u32]) -> Result<(Layout, Vec<u8>), Refusal> {
    let bits = u32::from(pixel.bits());
    let row = u32::try_from(u64::from(size.width).saturating_mul(u64::from(bits)).div_ceil(8)).map_err(|_| Refusal::ValueOverflow)?;
    let pitch = row_bytes(Row { width: size.width, bits }).ok_or(Refusal::ValueOverflow)?;
    let pixels = pitch.checked_mul(size.height).ok_or(Refusal::ValueOverflow)?;
    let (compression, masks): (u32, &[u32]) = match (pixel, heading) {
        (Pixel::Bgr565, _) => (BITFIELDS, &MASKS_565),
        (Pixel::Bgra32, Heading::V5) => (BITFIELDS, &MASKS_8888),
        _ => (0, &[]),
    };
    let colors: Vec<[u8; 4]> = if pixel.indexed() { colors.iter().map(|color| color.to_le_bytes()).collect() } else { Vec::new() };
    let used = u32::try_from(colors.len()).map_err(|_| Refusal::ValueOverflow)?;
    let info = Info { width: size.width, height: size.height, bits: u16::from(pixel.bits()), compression, image_size: 0, per_meter: density, used, important: used, masks, colors: &colors };
    let head = match (pixel, heading) {
        (Pixel::Bgra32, Heading::V5) => v5_header(&info, ALPHA, pixels),
        _ => written(&info, pixels),
    };
    let head = head.ok_or(Refusal::ValueOverflow)?;
    let offset = u32::try_from(head.len()).map_err(|_| Refusal::ValueOverflow)?;
    Ok((Layout { row, pitch, offset, pixels }, head))
}

/// 32bppBGRA の赤・緑・青の覆い。
const MASKS_8888: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];
/// 32bppBGRA の不透明度の覆い。
const ALPHA: Alpha = Alpha(0xFF00_0000);

/// BMP の見出しの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heading {
    /// BITMAPINFOHEADER。
    Info,
    /// BITMAPV5HEADER (設定を真にした 32bppBGRA)。
    V5,
}

/// SetResolution の 1 インチの画素数を、1 メートルの画素数にする。
///
/// # 契約
/// - 拒む: 四捨五入して 1 に満たない値と非数は `None`
/// - 後: 四捨五入した値。31 ビットを超える値は 0x7FFFFFFF @test(densities_are_rounded)
#[must_use]
pub fn per_metre(per_inch: f64) -> Option<u32> {
    let rounded = per_inch / METRES_PER_INCH + 0.5;
    if rounded >= f64::from(i32::MAX) {
        return Some(i32::MAX.cast_unsigned());
    }
    if rounded.is_nan() || rounded < 1.0 {
        return None;
    }
    // 1 以上 2^31 未満の数の整数の部分を、指数の分だけ仮数をずらして取る。
    let bits = rounded.to_bits();
    let exponent = (bits >> 52) & 0x7FF;
    let mantissa = (bits & 0x000F_FFFF_FFFF_FFFF) | 0x0010_0000_0000_0000;
    u32::try_from(mantissa >> 1075_u64.saturating_sub(exponent)).ok()
}
