//! 画素の形式の GUID (GUID_WICPixelFormat*) と [`Format`]。

use sake_image::{Depth, Format};

use sake::win::ole32::com::guid;

/// 形式の GUID の多くに共通の頭と Data4 で、最後のバイトだけが違う GUID。
///
/// # 契約
/// - 後: 6FDDC324-4E03-4BFE-B185-3D77768DC9xx @kani(wic_formats_round_trip)
const fn common(last: u8) -> [u8; 16] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, _] = guid(0x6FDDC324_4E03_4BFE_B185_3D77768DC900);
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, last]
}

/// GUID_WICPixelFormatDontCare。
pub(super) const DONT_CARE: [u8; 16] = common(0);

/// 形式の GUID。
///
/// # 契約
/// - 後: wincodec.h の GUID で、形式ごとに違う @kani(wic_formats_round_trip) @test(sake::guests wicbitmap::the_default_host_matches_windows)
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
        Format::Rgb32 => guid(0xD98C6B95_3EFE_47D6_BB25_EB1748AB0CF1),
        Format::Rgba32 => guid(0xF5C7AD2D_6A8D_43DD_A7A8_A29935261AE9),
        Format::Prgba32 => guid(0x3CC4A650_A527_4D37_A916_3142C7EBEDBA),
        Format::Alpha8 => guid(0xE6CD0116_EEBA_4161_AA85_27DD9FB3A895),
    }
}

/// GUID の形式。
///
/// # 契約
/// - 拒む: 扱う形式の GUID でなければ `None`
/// - 後: [`guid_of`] がその GUID になる形式 @kani(wic_formats_round_trip) @test(sake::guests wicbitmap::the_default_host_matches_windows)
pub(super) fn format_of(guid: [u8; 16]) -> Option<Format> {
    Format::ALL.into_iter().find(|&format| guid_of(format) == guid)
}

#[cfg(kani)]
mod proofs;
