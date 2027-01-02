//! GDI+ の絵の画素の色の並び (`PixelFormat`)。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use std::num::NonZeroU32;

/// 画素の色の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum PixelFormat {
    /// 決まっていない (0)。呼び元の画素を使う絵だけに使え、画素の大きさが無い。
    Undefined,
    /// パレットの番号、1 ビット。
    Index1,
    /// パレットの番号、4 ビット。
    Index4,
    /// パレットの番号、8 ビット。
    Index8,
    /// 灰色、16 ビット。
    Gray16,
    /// 青・緑・赤 5 ビットずつ。
    Rgb555,
    /// 青 5・緑 6・赤 5 ビット。
    Rgb565,
    /// 青・緑・赤 5 ビットずつと不透明度 1 ビット。
    Argb1555,
    /// 青・緑・赤 8 ビットずつ。
    Rgb24,
    /// 青・緑・赤 8 ビットずつと、使わない 8 ビット。
    Rgb32,
    /// 青・緑・赤・不透明度 8 ビットずつ。
    Argb32,
    /// 不透明度を掛けた青・緑・赤と不透明度、8 ビットずつ。
    Pargb32,
    /// 青・緑・赤 16 ビットずつ。
    Rgb48,
    /// 青・緑・赤・不透明度 16 ビットずつ。
    Argb64,
    /// 不透明度を掛けた青・緑・赤と不透明度、16 ビットずつ。
    Pargb64,
    /// 印刷の四色、8 ビットずつ。
    Cmyk32,
}

/// 番号の、不透明度を持つ印 (PixelFormatAlpha)。
const ALPHA: u32 = 0x0004_0000;

impl PixelFormat {
    /// 全ての並び。
    pub const ALL: [PixelFormat; 16] = [
        PixelFormat::Undefined,
        PixelFormat::Index1,
        PixelFormat::Index4,
        PixelFormat::Index8,
        PixelFormat::Gray16,
        PixelFormat::Rgb555,
        PixelFormat::Rgb565,
        PixelFormat::Argb1555,
        PixelFormat::Rgb24,
        PixelFormat::Rgb32,
        PixelFormat::Argb32,
        PixelFormat::Pargb32,
        PixelFormat::Rgb48,
        PixelFormat::Argb64,
        PixelFormat::Pargb64,
        PixelFormat::Cmyk32,
    ];

    /// ゲストの番号 `code` の並び。
    ///
    /// # 契約
    /// - 拒む: GDI+ に無い番号なら `None`
    /// - 後: [`PixelFormat::code`] が `code` の並び @kani(gdiplus_pixel_formats)
    #[must_use]
    pub fn of(code: u32) -> Option<PixelFormat> {
        PixelFormat::ALL.into_iter().find(|format| format.code() == code)
    }

    /// ゲストの番号。
    ///
    /// # 契約
    /// - 後: PixelFormat の番号で、並びごとに違う @kani(gdiplus_pixel_formats)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            PixelFormat::Undefined => 0,
            PixelFormat::Index1 => 0x0003_0101,
            PixelFormat::Index4 => 0x0003_0402,
            PixelFormat::Index8 => 0x0003_0803,
            PixelFormat::Gray16 => 0x0010_1004,
            PixelFormat::Rgb555 => 0x0002_1005,
            PixelFormat::Rgb565 => 0x0002_1006,
            PixelFormat::Argb1555 => 0x0006_1007,
            PixelFormat::Rgb24 => 0x0002_1808,
            PixelFormat::Rgb32 => 0x0002_2009,
            PixelFormat::Argb32 => 0x0026_200a,
            PixelFormat::Pargb32 => 0x000e_200b,
            PixelFormat::Rgb48 => 0x0010_300c,
            PixelFormat::Argb64 => 0x0034_400d,
            PixelFormat::Pargb64 => 0x001c_400e,
            PixelFormat::Cmyk32 => 0x0000_200f,
        }
    }

    /// 一つの画素のビット数。
    ///
    /// # 契約
    /// - 後: 番号の 8 から 15 のビット。[`PixelFormat::Undefined`] だけが 0 で、8 より小さければ 1 か 4、他は 8 の倍数 @kani(gdiplus_pixel_formats)
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.code() >> 8 & 0xff
    }

    /// パレットの番号の並びか。
    ///
    /// # 契約
    /// - 後: 番号の、パレットの印 (PixelFormatIndexed) が立っていれば真 @kani(gdiplus_pixel_formats)
    #[must_use]
    pub const fn indexed(self) -> bool {
        matches!(self, PixelFormat::Index1 | PixelFormat::Index4 | PixelFormat::Index8)
    }

    /// `GdipCloneBitmapArea` がこの形式の絵を形式 `to` へ写せるか。
    ///
    /// # 契約
    /// - 後: 16 ビットの灰色と他の形式の間は写せない (guest/gdipcba.golden) @proptest(sake_gdiplus_rules::pixel::area::tests::only_gray_stays_gray)
    #[must_use]
    pub const fn converts_to(self, to: PixelFormat) -> bool {
        matches!(self, PixelFormat::Gray16) == matches!(to, PixelFormat::Gray16)
    }

    /// 絵の印 (`ImageFlags`)。
    ///
    /// # 契約
    /// - 後: 不透明度を持つかパレットの番号の並びなら 2 (ImageFlagsHasAlpha)、他は 0 @test(sake::guests gdipbmp::the_default_host_matches_windows)
    #[flux_rs::spec(fn(PixelFormat) -> u32{v: v <= 2})]
    #[must_use]
    pub const fn image_flags(self) -> u32 {
        if self.indexed() || self.code() & ALPHA != 0 { 2 } else { 0 }
    }

    /// GDI+ が画素を持つ絵を作れるか。
    ///
    /// # 契約
    /// - 後: [`PixelFormat::Undefined`] でなければ真 @test(sake::guests gdipbmp::the_default_host_matches_windows)
    #[must_use]
    pub const fn has_size(self) -> bool {
        !matches!(self, PixelFormat::Undefined)
    }

    /// 一つのバイトに入る画素の数。
    ///
    /// # 契約
    /// - 後: 1 ビットなら 8、4 ビットなら 2、画素がバイト以上なら 1 @kani(gdiplus_pixel_places)
    #[must_use]
    pub const fn in_byte(self) -> NonZeroU32 {
        match self {
            PixelFormat::Index1 => NonZeroU32::MIN.saturating_add(7),
            PixelFormat::Index4 => NonZeroU32::MIN.saturating_add(1),
            PixelFormat::Undefined
            | PixelFormat::Index8
            | PixelFormat::Gray16
            | PixelFormat::Rgb555
            | PixelFormat::Rgb565
            | PixelFormat::Argb1555
            | PixelFormat::Rgb24
            | PixelFormat::Rgb32
            | PixelFormat::Argb32
            | PixelFormat::Pargb32
            | PixelFormat::Rgb48
            | PixelFormat::Argb64
            | PixelFormat::Pargb64
            | PixelFormat::Cmyk32 => NonZeroU32::MIN,
        }
    }

    /// 描く先にできる並びか。
    ///
    /// # 契約
    /// - 後: 灰色・四色・不透明度 1 ビットの色・決まっていない並びなら偽 @test(sake::guests gdipgfx::the_default_host_matches_windows)
    #[must_use]
    pub const fn paints(self) -> bool {
        !matches!(self, PixelFormat::Gray16 | PixelFormat::Cmyk32 | PixelFormat::Argb1555 | PixelFormat::Undefined)
    }

    /// 他の並びとの間で貸し出せるか。
    ///
    /// # 契約
    /// - 後: [`PixelFormat::Undefined`] と [`PixelFormat::Cmyk32`] でなければ真 @test(sake::guests gdiplock::the_default_host_matches_windows)
    #[must_use]
    pub const fn lends(self) -> bool {
        !matches!(self, PixelFormat::Undefined | PixelFormat::Cmyk32)
    }
}
