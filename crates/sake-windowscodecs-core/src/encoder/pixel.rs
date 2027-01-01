//! BMP が書く画素の形式と、SetPixelFormat が頼まれた形式の代わりに選ぶ形式。
//!
//! 全て Windows 実機 (guest/wicencbmp.golden) で、WIC に登録された全ての形式と知らない GUID について測った。

use sake_image::{Depth, Format};
use sake_num::guid;
use sake_save::Save;

use crate::format::{common, guid_of};

#[cfg(test)]
mod tests;

/// BMP に書ける画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixel {
    /// 1 ビットの索引。
    Index1,
    /// 4 ビットの索引。
    Index4,
    /// 8 ビットの索引。
    Index8,
    /// 16 ビットの BGR555。
    Bgr555,
    /// 16 ビットの BGR565。
    Bgr565,
    /// 24 ビットの BGR。
    Bgr24,
    /// 32 ビットの BGR。
    Bgr32,
    /// 32 ビットの BGRA。
    Bgra32,
    /// 32 ビットの乗算済み BGRA。
    Pbgra32,
    /// 64 ビットの固定小数の RGBA。
    Rgba64Fixed,
    /// 64 ビットの固定小数の BGRA。
    Bgra64Fixed,
}

/// GUID_WICPixelFormat64bppBGRAFixedPoint。
const BGRA_FIXED: [u8; 16] = guid(0x356DE33C_54D2_4A23_BB04_9B7BF9B1D42D);
/// GUID_WICPixelFormat64bppRGBAFixedPoint の、共通の GUID の最後のバイト。
const RGBA_FIXED: u8 = 0x1D;

/// 共通の GUID でない形式のうち、BGR24 のほかを選ぶもの。
const OTHERS: [([u8; 16], Pixel); 19] = [
    // 48bpp BGR fixed・64bpp RGB・32bpp HDR10・32bpp RGBA1010102 (と拡張範囲)・64bpp BGRA・48bpp BGR・64bpp pBGRA・
    // 96bpp RGB float・64bpp pRGBA half。
    (guid(0x49CA140E_CAB6_493B_9DDF_60187C37532A), Pixel::Rgba64Fixed),
    (guid(0xA1182111_186D_4D42_BC6A_9C8303A8DFF9), Pixel::Rgba64Fixed),
    (guid(0x9C215C5D_1ACC_4F0E_A4BC_70FB3AE8FD28), Pixel::Rgba64Fixed),
    (guid(0x25238D72_FCF9_4522_B514_5578E5AD55E0), Pixel::Rgba64Fixed),
    (guid(0x00DE6B9A_C101_434B_B502_D0165EE1122C), Pixel::Rgba64Fixed),
    (guid(0x1562FF7C_D352_46F9_979E_42976B792246), Pixel::Rgba64Fixed),
    (guid(0xE605A384_B468_46CE_BB2E_36F180E64313), Pixel::Rgba64Fixed),
    (guid(0x8C518E8E_A4EC_468B_AE70_C9A35A9C5530), Pixel::Rgba64Fixed),
    (guid(0xE3FED78F_E8DB_4ACF_84C1_E97F6136B327), Pixel::Rgba64Fixed),
    (guid(0x58AD26C2_C623_4D9D_B320_387E49F8C442), Pixel::Rgba64Fixed),
    // 8bpp Alpha・16bpp BGRA5551・32bpp RGBA・32bpp pRGBA。
    (guid(0xE6CD0116_EEBA_4161_AA85_27DD9FB3A895), Pixel::Bgra32),
    (guid(0x05EC7C2B_F1E6_4961_AD46_E1CC810A87D2), Pixel::Bgra32),
    (guid(0xF5C7AD2D_6A8D_43DD_A7A8_A29935261AE9), Pixel::Bgra32),
    (guid(0x3CC4A650_A527_4D37_A916_3142C7EBEDBA), Pixel::Bgra32),
    // 8bpp Cb・Gain・Depth・Cr・Y。
    (guid(0x1339F224_6BFE_4C3E_9302_E4F3A6D0CA2A), Pixel::Index8),
    (guid(0xA884022A_AF13_4C16_B746_619BF618B878), Pixel::Index8),
    (guid(0x4C9C9F45_1D89_4E31_9BC7_69343A0DCA69), Pixel::Index8),
    (guid(0xB8145053_2116_49F0_8835_ED844B205C51), Pixel::Index8),
    (guid(0x91B4DB54_2DF9_42F0_B449_2909BB3DF88E), Pixel::Index8),
];

/// GUID `asked` の形式を頼まれた BMP の SetPixelFormat が選ぶ形式。
///
/// # 契約
/// - 後: 索引と BGR の形式はそのまま、灰色は索引、透明度のある 32 ビット以下は BGRA、深い形式は 64 ビットの固定小数、
///   ほかと知らない GUID は BGR24 @test(every_pixel_is_chosen_for_its_own_guid) @test(sake::guests wicencbmp::the_default_host_matches_windows)
#[must_use]
pub fn negotiated(asked: [u8; 16]) -> Pixel {
    if asked == BGRA_FIXED {
        return Pixel::Bgra64Fixed;
    }
    if let Some(&(_, pixel)) = OTHERS.iter().find(|(other, _)| *other == asked) {
        return pixel;
    }
    let [.., last] = asked;
    if asked != common(last) {
        return Pixel::Bgr24;
    }
    match last {
        0x01 | 0x05 => Pixel::Index1,
        0x02 | 0x03 | 0x06 | 0x07 => Pixel::Index4,
        0x04 | 0x08 => Pixel::Index8,
        0x09 => Pixel::Bgr555,
        0x0A => Pixel::Bgr565,
        0x0E => Pixel::Bgr32,
        0x0F | 0x2C | 0x2E..=0x33 => Pixel::Bgra32,
        0x10 => Pixel::Pbgra32,
        0x0B | 0x11..=0x1B | 0x1D..=0x1F | 0x26..=0x2B | 0x2D | 0x34..=0x3B | 0x3D..=0x42 => Pixel::Rgba64Fixed,
        0x00 | 0x0C | 0x0D | 0x1C | 0x20..=0x25 | 0x3C | 0x43..=0xFF => Pixel::Bgr24,
    }
}

impl Pixel {
    /// 形式の GUID。
    ///
    /// # 契約
    /// - 後: [`negotiated`] がその形式を選ぶ GUID @test(every_pixel_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Pixel::Index1 => guid_of(Format::Index(Depth::One)),
            Pixel::Index4 => guid_of(Format::Index(Depth::Four)),
            Pixel::Index8 => guid_of(Format::Index(Depth::Eight)),
            Pixel::Bgr555 => guid_of(Format::Bgr555),
            Pixel::Bgr565 => guid_of(Format::Bgr565),
            Pixel::Bgr24 => guid_of(Format::Bgr24),
            Pixel::Bgr32 => guid_of(Format::Bgr32),
            Pixel::Bgra32 => guid_of(Format::Bgra32),
            Pixel::Pbgra32 => guid_of(Format::Pbgra32),
            Pixel::Rgba64Fixed => common(RGBA_FIXED),
            Pixel::Bgra64Fixed => BGRA_FIXED,
        }
    }

    /// 1 画素のビット数。
    ///
    /// # 契約
    /// - 後: 1・4・8・16・24・32・64 のどれか @test(every_pixel_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn bits(self) -> u8 {
        match self {
            Pixel::Index1 => 1,
            Pixel::Index4 => 4,
            Pixel::Index8 => 8,
            Pixel::Bgr555 | Pixel::Bgr565 => 16,
            Pixel::Bgr24 => 24,
            Pixel::Bgr32 | Pixel::Bgra32 | Pixel::Pbgra32 => 32,
            Pixel::Rgba64Fixed | Pixel::Bgra64Fixed => 64,
        }
    }

    /// 呼び出し元の行 `row` を、ファイルに置く並びにする。BMP の 64 ビットは青・緑・赤・アルファの順なので、RGBA の固定小数は赤と
    /// 青を入れ替える。
    ///
    /// # 契約
    /// - 後: RGBA の固定小数は 8 バイトごとに 1 語目と 3 語目が入れ替わり、ほかの形式は変わらない @test(only_rgba_fixed_swaps_red_and_blue)
    pub fn store(self, row: &mut [u8]) {
        match self {
            Pixel::Rgba64Fixed => {
                for pixel in row.as_chunks_mut::<8>().0 {
                    let [r0, r1, g0, g1, b0, b1, a0, a1] = *pixel;
                    *pixel = [b0, b1, g0, g1, r0, r1, a0, a1];
                }
            }
            Pixel::Index1 | Pixel::Index4 | Pixel::Index8 | Pixel::Bgr555 | Pixel::Bgr565 | Pixel::Bgr24 | Pixel::Bgr32 | Pixel::Bgra32 | Pixel::Pbgra32 | Pixel::Bgra64Fixed => {}
        }
    }

    /// パレットが要るか。
    ///
    /// # 契約
    /// - 後: 索引の形式だけ真 @test(every_pixel_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn indexed(self) -> bool {
        matches!(self, Pixel::Index1 | Pixel::Index4 | Pixel::Index8)
    }
}
