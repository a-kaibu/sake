//! 画素の形式の GUID (GUID_WICPixelFormat*) と [`Format`]。

use sake_image::{Depth, Format};

use crate::win::ole32::com::guid;

/// 形式の GUID の多くに共通の頭と Data4 で、最後のバイトだけが違う GUID。
///
/// # 契約
/// - 後: 6FDDC324-4E03-4BFE-B185-3D77768DC9xx @kani(wic_formats_round_trip)
///
/// 篩型で絞らない: 最後のバイトはどの値でも
#[flux_rs::spec(fn(u8) -> [u8; 16])]
const fn common(last: u8) -> [u8; 16] {
    guid(0x6FDD_C324, 0x4E03, 0x4BFE, [0xB1, 0x85, 0x3D, 0x77, 0x76, 0x8D, 0xC9, last])
}

/// GUID_WICPixelFormatDontCare。
pub(super) const DONT_CARE: [u8; 16] = common(0);

/// 形式の GUID。
///
/// # 契約
/// - 後: wincodec.h の GUID で、形式ごとに違う @kani(wic_formats_round_trip) @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
#[flux_rs::spec(fn(Format) -> [u8; 16])]
pub(super) const fn guid_of(format: Format) -> [u8; 16] {
    match format {
        Format::Index(Depth::One) => common(0x01),
        Format::Index(Depth::Two) => common(0x02),
        Format::Index(Depth::Four) => common(0x03),
        Format::Index(Depth::Eight) => common(0x04),
        Format::BlackWhite => common(0x05),
        Format::Gray2 => common(0x06),
        Format::Gray4 => common(0x07),
        Format::Gray8 => common(0x08),
        Format::Bgr555 => common(0x09),
        Format::Bgr565 => common(0x0A),
        Format::Gray16 => common(0x0B),
        Format::Bgr24 => common(0x0C),
        Format::Rgb24 => common(0x0D),
        Format::Bgr32 => common(0x0E),
        Format::Bgra32 => common(0x0F),
        Format::Pbgra32 => common(0x10),
        Format::Rgb48 => common(0x15),
        Format::Rgba64 => common(0x16),
        Format::Cmyk32 => common(0x1C),
        Format::Rgb32 => guid(0xD98C_6B95, 0x3EFE, 0x47D6, [0xBB, 0x25, 0xEB, 0x17, 0x48, 0xAB, 0x0C, 0xF1]),
        Format::Rgba32 => guid(0xF5C7_AD2D, 0x6A8D, 0x43DD, [0xA7, 0xA8, 0xA2, 0x99, 0x35, 0x26, 0x1A, 0xE9]),
        Format::Prgba32 => guid(0x3CC4_A650, 0xA527, 0x4D37, [0xA9, 0x16, 0x31, 0x42, 0xC7, 0xEB, 0xED, 0xBA]),
        Format::Alpha8 => guid(0xE6CD_0116, 0xEEBA, 0x4161, [0xAA, 0x85, 0x27, 0xDD, 0x9F, 0xB3, 0xA8, 0x95]),
    }
}

/// GUID の形式。
///
/// # 契約
/// - 拒む: 扱う形式の GUID でなければ `None`
/// - 後: [`guid_of`] がその GUID になる形式 @kani(wic_formats_round_trip) @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: GUID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn([u8; 16]) -> Option<Format>)]
pub(super) fn format_of(guid: [u8; 16]) -> Option<Format> {
    Format::ALL.into_iter().find(|&format| guid_of(format) == guid)
}

#[cfg(kani)]
mod proofs;
