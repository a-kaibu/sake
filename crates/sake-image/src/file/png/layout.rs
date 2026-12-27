//! 色の形ごとの行の並び。

use super::*;

/// 一行の画素の並べ替え。
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub(super) format: Format,
    pub(super) color: Color,
    pub(super) wide: bool,
    /// 透明にする色 (標本ごとの 16 ビット)。
    pub(super) key: Option<[u16; 3]>,
}

impl Layout {
    /// 色の種類・深さ・透明色の塊から決める。
    ///
    /// # 契約
    /// - 拒む: 深さが色の種類に無ければ `Header`
    /// - 後: 答える形式。透明色のある灰色は索引 (16 ビットなら Rgba64)、透明色のある三色は透明度つき。三色の透明色は 6 バイトだけを受ける @test(pictures_match_the_measured_files)
    pub(super) fn new(color: Color, depth: u8, clear: Option<&[u8]>) -> Result<Layout, Fault> {
        let key = clear.and_then(|clear| key(color, depth, clear));
        let format = match (color, depth, key) {
            (Color::Gray, 1, None) => Format::BlackWhite,
            (Color::Gray, 2, None) => Format::Gray2,
            (Color::Gray, 4, None) => Format::Gray4,
            (Color::Gray, 8, None) => Format::Gray8,
            (Color::Gray, 16, None) => Format::Gray16,
            (Color::Gray | Color::Index, 1, _) => Format::Index(Depth::One),
            (Color::Gray | Color::Index, 2, _) => Format::Index(Depth::Two),
            (Color::Gray | Color::Index, 4, _) => Format::Index(Depth::Four),
            (Color::Gray | Color::Index, 8, _) => Format::Index(Depth::Eight),
            (Color::Rgb, 8, None) => Format::Bgr24,
            (Color::Rgb, 16, None) => Format::Rgb48,
            (Color::Rgb, 8, Some(_)) | (Color::GrayAlpha | Color::Rgba, 8, _) => Format::Bgra32,
            (Color::Gray | Color::Rgb, 16, Some(_)) | (Color::GrayAlpha | Color::Rgba, 16, _) => Format::Rgba64,
            _ => return Err(Fault::Header),
        };
        Ok(Layout { format, color, wide: depth == 16, key })
    }

    /// 透明色のある 8 ビット以下の灰色のパレット。
    ///
    /// # 契約
    /// - 拒む: 索引の形式で答えなければ `None`
    /// - 後: 0 から白までの段。透明色の下のビットの段は透明な黒 @test(pictures_match_the_measured_files)
    pub(super) fn gray_palette(&self) -> Option<Palette> {
        let (Format::Index(depth), Some([key, _, _])) = (self.format, self.key) else { return None };
        let last = depth.mask();
        let [low, _] = key.to_le_bytes();
        let colors = (0..=last).map(|level| {
            let gray = u32::from(level).wrapping_mul(255) / u32::from(last).at_least_one();
            if level == low & last { 0 } else { 0xff00_0000 | gray.wrapping_mul(0x01_0101) }
        });
        Palette::custom(colors.collect())
    }

    /// ファイルの一行を、答える形式の一行にする。
    ///
    /// # 契約
    /// - 後: 1 バイトに収まる画素と灰色はそのまま、三色は青から (16 ビットは赤から、小さい桁を先に)、透明色の画素の透明度は 0 @test(pictures_match_the_measured_files)
    pub(super) fn row(&self, line: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(line.len());
        let seen = |pixel: [u16; 3]| if self.key == Some(pixel) { 0 } else { 0xff };
        match (self.color, self.wide) {
            (Color::Index | Color::Gray, false) => out.extend_from_slice(line),
            (Color::Rgb, false) => {
                for &[red, green, blue] in line.as_chunks::<3>().0 {
                    out.extend_from_slice(&[blue, green, red]);
                    if self.key.is_some() {
                        out.push(seen([red, green, blue].map(u16::from)));
                    }
                }
            }
            (Color::GrayAlpha, false) => {
                for &[gray, alpha] in line.as_chunks::<2>().0 {
                    out.extend_from_slice(&[gray, gray, gray, alpha]);
                }
            }
            (Color::Rgba, false) => {
                for &[red, green, blue, alpha] in line.as_chunks::<4>().0 {
                    out.extend_from_slice(&[blue, green, red, alpha]);
                }
            }
            (Color::Gray, true) => {
                for &[high, low] in line.as_chunks::<2>().0 {
                    if self.key.is_some() {
                        let alpha = seen([u16::from_be_bytes([high, low]); 3]);
                        out.extend_from_slice(&[low, high, low, high, low, high, alpha, alpha]);
                    } else {
                        out.extend_from_slice(&[low, high]);
                    }
                }
            }
            (Color::Rgb, true) => {
                for &[r1, r0, g1, g0, b1, b0] in line.as_chunks::<6>().0 {
                    out.extend_from_slice(&[r0, r1, g0, g1, b0, b1]);
                    if self.key.is_some() {
                        let alpha = seen([[r0, r1], [g0, g1], [b0, b1]].map(u16::from_le_bytes));
                        out.extend_from_slice(&[alpha, alpha]);
                    }
                }
            }
            (Color::GrayAlpha, true) => {
                for &[high, low, a1, a0] in line.as_chunks::<4>().0 {
                    out.extend_from_slice(&[low, high, low, high, low, high, a0, a1]);
                }
            }
            (Color::Rgba | Color::Index, true) => {
                for &[high, low] in line.as_chunks::<2>().0 {
                    out.extend_from_slice(&[low, high]);
                }
            }
        }
        out
    }
}

/// `width` 画素の一行のバイト数。
///
/// # 契約
/// - 拒む: 番地の幅に収まらなければ `Pixels`
/// - 後: ビット数の積を 8 で割って切り上げた数 @test(pictures_match_the_measured_files)
pub(super) fn row_len(width: u32, bits: u32) -> Result<usize, Fault> {
    usize::try_from(u64::from(width).wrapping_mul(u64::from(bits)).div_ceil(8)).map_err(|_| Fault::Pixels)
}
