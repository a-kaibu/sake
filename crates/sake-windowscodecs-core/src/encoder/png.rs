//! PNG に書ける画素の形式と、SetPixelFormat が頼まれた形式の代わりに選ぶ形式。
//!
//! 全て Windows 実機 (guest/wicencpng.golden) で、共通の GUID の全てと、WIC に登録されたほかの形式と知らない GUID について測った。
//! PNG の行は赤が先で、16 ビットは上の桁が先。

use sake_image::png_write::Sample;
use sake_image::{Depth, Format};
use sake_num::guid;
use sake_save::Save;

use crate::format::{common, guid_of};

mod feed;
#[cfg(test)]
mod tests;

pub(super) use feed::fed;

/// PNG に書ける画素の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 1 ビットの索引。
    Index1,
    /// 2 ビットの索引。
    Index2,
    /// 4 ビットの索引。
    Index4,
    /// 8 ビットの索引。
    Index8,
    /// 白黒。
    BlackWhite,
    /// 2 ビットの灰色。
    Gray2,
    /// 4 ビットの灰色。
    Gray4,
    /// 8 ビットの灰色。
    Gray8,
    /// 16 ビットの灰色。
    Gray16,
    /// 24 ビットの BGR。
    Bgr24,
    /// 32 ビットの BGRA。
    Bgra32,
    /// 48 ビットの BGR。
    Bgr48,
    /// 64 ビットの BGRA。
    Bgra64,
    /// 48 ビットの RGB。
    Rgb48,
    /// 64 ビットの RGBA。
    Rgba64,
}

/// GUID_WICPixelFormat48bppBGR。
const BGR48: [u8; 16] = guid(0x1562FF7C_D352_46F9_979E_42976B792246);
/// GUID_WICPixelFormat64bppBGRA。
const BGRA64: [u8; 16] = guid(0xE605A384_B468_46CE_BB2E_36F180E64313);

/// 共通の GUID でない形式のうち、BGRA32 のほかを選ぶもの。
const OTHERS: [([u8; 16], Kind); 19] = [
    (guid(0x49CA140E_CAB6_493B_9DDF_60187C37532A), Kind::Rgb48),
    (guid(0xA1182111_186D_4D42_BC6A_9C8303A8DFF9), Kind::Rgb48),
    (guid(0xE3FED78F_E8DB_4ACF_84C1_E97F6136B327), Kind::Rgb48),
    (guid(0x356DE33C_54D2_4A23_BB04_9B7BF9B1D42D), Kind::Rgba64),
    (guid(0x9C215C5D_1ACC_4F0E_A4BC_70FB3AE8FD28), Kind::Rgba64),
    (guid(0x25238D72_FCF9_4522_B514_5578E5AD55E0), Kind::Rgba64),
    (guid(0x8C518E8E_A4EC_468B_AE70_C9A35A9C5530), Kind::Rgba64),
    (guid(0x58AD26C2_C623_4D9D_B320_387E49F8C442), Kind::Rgba64),
    (guid(0xA5022B24_7109_443B_9948_25B6ED8F39FD), Kind::Bgr24),
    (guid(0x837D6738_208A_43E0_8995_79AB74407402), Kind::Bgr24),
    (guid(0xFF95BA6E_11E0_4263_BB45_01721F3460A4), Kind::Bgr24),
    (guid(0xD98C6B95_3EFE_47D6_BB25_EB1748AB0CF1), Kind::Bgr24),
    (guid(0x1339F224_6BFE_4C3E_9302_E4F3A6D0CA2A), Kind::Gray8),
    (guid(0xA884022A_AF13_4C16_B746_619BF618B878), Kind::Gray8),
    (guid(0x4C9C9F45_1D89_4E31_9BC7_69343A0DCA69), Kind::Gray8),
    (guid(0xB8145053_2116_49F0_8835_ED844B205C51), Kind::Gray8),
    (guid(0x91B4DB54_2DF9_42F0_B449_2909BB3DF88E), Kind::Gray8),
    (BGR48, Kind::Bgr48),
    (BGRA64, Kind::Bgra64),
];

/// GUID `asked` の形式を頼まれた PNG の SetPixelFormat が選ぶ形式。
///
/// # 契約
/// - 後: 書ける形式はそのまま、ほかは表と共通の GUID の最後のバイトの答え。知らない GUID は BGRA32 @test(every_kind_is_chosen_for_its_own_guid) @test(sake::guests wicencpng::the_default_host_matches_windows)
#[must_use]
pub fn negotiated(asked: [u8; 16]) -> Kind {
    if let Some(&(_, kind)) = OTHERS.iter().find(|(other, _)| *other == asked) {
        return kind;
    }
    let [.., last] = asked;
    if asked != common(last) {
        return Kind::Bgra32;
    }
    match last {
        0x01 => Kind::Index1,
        0x02 => Kind::Index2,
        0x03 => Kind::Index4,
        0x04 => Kind::Index8,
        0x05 => Kind::BlackWhite,
        0x06 => Kind::Gray2,
        0x07 => Kind::Gray4,
        0x08 => Kind::Gray8,
        0x09 | 0x0A | 0x0C..=0x0E | 0x1C | 0x20..=0x25 => Kind::Bgr24,
        0x0B | 0x11 | 0x13 | 0x3E | 0x3F => Kind::Gray16,
        0x12 | 0x14 | 0x15 | 0x18 | 0x1B | 0x1F | 0x26..=0x2B | 0x3B | 0x3D | 0x40..=0x42 => Kind::Rgb48,
        0x16 | 0x17 | 0x19 | 0x1A | 0x1D | 0x1E | 0x2D | 0x34..=0x3A => Kind::Rgba64,
        0x00 | 0x0F | 0x10 | 0x2C | 0x2E..=0x33 | 0x3C | 0x43..=0xFF => Kind::Bgra32,
    }
}

impl Kind {
    /// 形式の GUID。
    ///
    /// # 契約
    /// - 後: [`negotiated`] がその形式を選ぶ GUID @test(every_kind_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Kind::Index1 => guid_of(Format::Index(Depth::One)),
            Kind::Index2 => common(0x02),
            Kind::Index4 => guid_of(Format::Index(Depth::Four)),
            Kind::Index8 => guid_of(Format::Index(Depth::Eight)),
            Kind::BlackWhite => guid_of(Format::BlackWhite),
            Kind::Gray2 => guid_of(Format::Gray2),
            Kind::Gray4 => guid_of(Format::Gray4),
            Kind::Gray8 => guid_of(Format::Gray8),
            Kind::Gray16 => guid_of(Format::Gray16),
            Kind::Bgr24 => guid_of(Format::Bgr24),
            Kind::Bgra32 => guid_of(Format::Bgra32),
            Kind::Bgr48 => BGR48,
            Kind::Bgra64 => BGRA64,
            Kind::Rgb48 => guid_of(Format::Rgb48),
            Kind::Rgba64 => guid_of(Format::Rgba64),
        }
    }

    /// PNG の画素の持ち方。
    ///
    /// # 契約
    /// - 後: ビット数が同じ持ち方 @test(every_kind_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn sample(self) -> Sample {
        match self {
            Kind::Index1 => Sample::Indexed1,
            Kind::Index2 => Sample::Indexed2,
            Kind::Index4 => Sample::Indexed4,
            Kind::Index8 => Sample::Indexed8,
            Kind::BlackWhite => Sample::Gray1,
            Kind::Gray2 => Sample::Gray2,
            Kind::Gray4 => Sample::Gray4,
            Kind::Gray8 => Sample::Gray8,
            Kind::Gray16 => Sample::Gray16,
            Kind::Bgr24 => Sample::Rgb8,
            Kind::Bgra32 => Sample::Rgba8,
            Kind::Bgr48 | Kind::Rgb48 => Sample::Rgb16,
            Kind::Bgra64 | Kind::Rgba64 => Sample::Rgba16,
        }
    }

    /// パレットが要るか。
    ///
    /// # 契約
    /// - 後: 索引の形式だけ真 @test(every_kind_is_chosen_for_its_own_guid)
    #[must_use]
    pub const fn indexed(self) -> bool {
        matches!(self, Kind::Index1 | Kind::Index2 | Kind::Index4 | Kind::Index8)
    }

    /// PLTE と tRNS にする色 (赤・緑・青・不透明度)。索引の形式はそのまま、色の形式は不透明にして参考の色にし、灰色は持たない。
    ///
    /// # 契約
    /// - 後: `colors` (ARGB) の順の色 @test(colors_follow_the_kind)
    #[must_use]
    pub fn palette(self, colors: &[u32]) -> Vec<[u8; 4]> {
        let keeps = |alpha: u8| if self.indexed() { alpha } else { u8::MAX };
        match self {
            Kind::BlackWhite | Kind::Gray2 | Kind::Gray4 | Kind::Gray8 | Kind::Gray16 => Vec::new(),
            Kind::Index1 | Kind::Index2 | Kind::Index4 | Kind::Index8 | Kind::Bgr24 | Kind::Bgra32 | Kind::Bgr48 | Kind::Bgra64 | Kind::Rgb48 | Kind::Rgba64 => colors
                .iter()
                .map(|color| {
                    let [blue, green, red, alpha] = color.to_le_bytes();
                    [red, green, blue, keeps(alpha)]
                })
                .collect(),
        }
    }

    /// WIC の並びの行 `row` を、PNG の並びにする (赤を先に、16 ビットは上の桁を先に)。
    ///
    /// # 契約
    /// - 後: 画素ごとの並べ替え @test(rows_are_put_in_png_order)
    pub fn store(self, row: &mut [u8]) {
        match self {
            Kind::Bgr24 => row.as_chunks_mut::<3>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2)),
            Kind::Bgra32 => row.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2)),
            Kind::Gray16 | Kind::Rgb48 | Kind::Rgba64 => row.as_chunks_mut::<2>().0.iter_mut().for_each(|value| value.swap(0, 1)),
            Kind::Bgr48 => {
                for pixel in row.as_chunks_mut::<6>().0 {
                    let [b0, b1, g0, g1, r0, r1] = *pixel;
                    *pixel = [r1, r0, g1, g0, b1, b0];
                }
            }
            Kind::Bgra64 => {
                for pixel in row.as_chunks_mut::<8>().0 {
                    let [b0, b1, g0, g1, r0, r1, a0, a1] = *pixel;
                    *pixel = [r1, r0, g1, g0, b1, b0, a1, a0];
                }
            }
            Kind::Index1 | Kind::Index2 | Kind::Index4 | Kind::Index8 | Kind::BlackWhite | Kind::Gray2 | Kind::Gray4 | Kind::Gray8 => {}
        }
    }
}
