//! WIC の絵の源から作るビットマップ (CreateBitmapFromWicBitmap) の判定。
//!
//! guest/d2dwic.golden で測った。源の画素は変換せず、源の形式に対応する DXGI の形式のビットマップへそのまま写す。
//! 調べる順は、源の形式、透けの扱い、記述の形式。

use sake_geom::Size;
use sake_save::Save;
use sake_vector::form::{Format, IGNORED, PREMULTIPLIED, RGBA, BGRA};

use super::Refused;

pub mod making;
#[cfg(test)]
mod tests;

/// D2D1_ALPHA_MODE_STRAIGHT。
const STRAIGHT: u32 = 2;
/// DXGI_FORMAT_R16G16B16A16_UNORM。
const DEEP: u32 = 11;
/// DXGI_FORMAT_A8_UNORM。
const COVERAGE: u32 = 65;

/// 装置の文脈の CreateBitmapFromWicBitmap の選択肢と色の文脈への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Options {
    /// ビットマップを作る。
    Made,
    /// E_INVALIDARG。
    Invalid,
    /// 測っていない。
    Unmeasured,
}

/// 記述の選択肢の二語。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// D2D1_BITMAP_OPTIONS。
    pub options: u32,
    /// 色の文脈のポインタ。
    pub colors: u32,
}

/// 記述の選択肢の二語への答え。
///
/// # 契約
/// - 後: 色の文脈があれば測っていない。選択肢 0、TARGET、TARGET と CANNOT_DRAW は作り、CANNOT_DRAW、CPU_READ、GDI_COMPATIBLE だけは E_INVALIDARG、他は測っていない @test(sake_d2d1_core::wic::tests::only_drawable_or_target_options_are_made) @test(sake::guests d2dwic::the_default_host_matches_windows)
#[must_use]
pub const fn options(asked: Asked) -> Options {
    match (asked.colors, asked.options) {
        (0, 0 | 1 | 3) => Options::Made,
        (0, 2 | 4 | 8) => Options::Invalid,
        _ => Options::Unmeasured,
    }
}

/// ビットマップにできる源の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// 32bppPBGRA。
    PremultipliedBgra,
    /// 32bppBGRA。
    Bgra,
    /// 32bppBGR。
    Bgr,
    /// 32bppPRGBA。
    PremultipliedRgba,
    /// 32bppRGBA。
    Rgba,
    /// 32bppRGB。
    Rgb,
    /// 8bppAlpha。
    Alpha,
    /// 64bppPRGBA。
    DeepPremultipliedRgba,
}

/// `6FDDC324-4E03-4BFE-B185-3D77768DC9xx` の形の WIC の画素の形式。
const fn wic(last: u8) -> [u8; 16] {
    [0x24, 0xC3, 0xDD, 0x6F, 0x03, 0x4E, 0xFE, 0x4B, 0xB1, 0x85, 0x3D, 0x77, 0x76, 0x8D, 0xC9, last]
}

/// GUID_WICPixelFormat32bppPRGBA。
const PRGBA: [u8; 16] = [0x50, 0xA6, 0xC4, 0x3C, 0x27, 0xA5, 0x37, 0x4D, 0xA9, 0x16, 0x31, 0x42, 0xC7, 0xEB, 0xED, 0xBA];
/// GUID_WICPixelFormat32bppRGBA。
const STRAIGHT_RGBA: [u8; 16] = [0x2D, 0xAD, 0xC7, 0xF5, 0x8D, 0x6A, 0xDD, 0x43, 0xA7, 0xA8, 0xA2, 0x99, 0x35, 0x26, 0x1A, 0xE9];
/// GUID_WICPixelFormat32bppRGB。
const RGB: [u8; 16] = [0x95, 0x6B, 0x8C, 0xD9, 0xFE, 0x3E, 0xD6, 0x47, 0xBB, 0x25, 0xEB, 0x17, 0x48, 0xAB, 0x0C, 0xF1];
/// GUID_WICPixelFormat8bppAlpha。
const ALPHA: [u8; 16] = [0x16, 0x01, 0xCD, 0xE6, 0xBA, 0xEE, 0x61, 0x41, 0xAA, 0x85, 0x27, 0xDD, 0x9F, 0xB3, 0xA8, 0x95];

/// ビットマップの記述。0 は源に任せ、記述が無ければ両方 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// 形式 (DXGI_FORMAT)。
    pub format: u32,
    /// 透けの扱い (D2D1_ALPHA_MODE)。
    pub alpha: u32,
}

impl Source {
    /// 全ての形式。
    pub const ALL: [Source; 8] =
        [Source::PremultipliedBgra, Source::Bgra, Source::Bgr, Source::PremultipliedRgba, Source::Rgba, Source::Rgb, Source::Alpha, Source::DeepPremultipliedRgba];

    /// GetPixelFormat の答え `guid` の形式。ビットマップにできない形式は `None`。
    ///
    /// # 契約
    /// - 拒む: 他の GUID は `None`
    /// - 後: [`Source::guid`] の逆 @test(sake-d2d1-core wic::tests)
    #[must_use]
    pub fn of(guid: &[u8; 16]) -> Option<Source> {
        Source::ALL.into_iter().find(|source| source.guid() == *guid)
    }

    /// 形式の GUID。
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Source::PremultipliedBgra => wic(0x10),
            Source::Bgra => wic(0x0F),
            Source::Bgr => wic(0x0E),
            Source::PremultipliedRgba => PRGBA,
            Source::Rgba => STRAIGHT_RGBA,
            Source::Rgb => RGB,
            Source::Alpha => ALPHA,
            Source::DeepPremultipliedRgba => wic(0x17),
        }
    }

    /// 一画素のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Source::Alpha => 1,
            Source::DeepPremultipliedRgba => 8,
            Source::PremultipliedBgra | Source::Bgra | Source::Bgr | Source::PremultipliedRgba | Source::Rgba | Source::Rgb => 4,
        }
    }

    /// 作るビットマップの DXGI の形式。
    const fn code(self) -> u32 {
        match self {
            Source::PremultipliedBgra | Source::Bgra | Source::Bgr => BGRA,
            Source::PremultipliedRgba | Source::Rgba | Source::Rgb => RGBA,
            Source::Alpha => COVERAGE,
            Source::DeepPremultipliedRgba => DEEP,
        }
    }

    /// 記述が透けの扱いを任せたときの扱い。
    const fn alpha(self) -> u32 {
        match self {
            Source::PremultipliedBgra | Source::PremultipliedRgba | Source::DeepPremultipliedRgba => PREMULTIPLIED,
            Source::Bgr | Source::Rgb => IGNORED,
            Source::Bgra | Source::Rgba | Source::Alpha => STRAIGHT,
        }
    }

    /// ビットマップが持てる透けの扱い `alpha` か。
    const fn holds(self, alpha: u32) -> bool {
        match self {
            Source::PremultipliedBgra | Source::Bgra | Source::PremultipliedRgba | Source::Rgba | Source::DeepPremultipliedRgba => matches!(alpha, PREMULTIPLIED | IGNORED),
            Source::Bgr | Source::Rgb => alpha == IGNORED,
            Source::Alpha => matches!(alpha, PREMULTIPLIED | STRAIGHT),
        }
    }

    /// 記述 `named` で作るビットマップの形式。
    ///
    /// # 契約
    /// - 拒む: 持てない透けの扱いは [`Refused::PixelFormat`]、源の形式でも 0 でもない形式は [`Refused::Argument`]
    /// - 後: 源の形式に対応する DXGI の形式と、頼んだか源の透けの扱い @kani(d2d_wic_bitmaps) @test(sake-d2d1-core wic::tests)
    pub const fn bitmap(self, Named { format, alpha }: Named) -> Result<Format, Refused> {
        let alpha = if alpha == 0 { self.alpha() } else { alpha };
        if !self.holds(alpha) {
            Err(Refused::PixelFormat)
        } else if format != 0 && format != self.code() {
            Err(Refused::Argument)
        } else {
            Ok(Format { code: self.code(), alpha })
        }
    }

    /// 大きさ `size` の画素を源から写す、一行のバイト数と全体のバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの数に入らなければ [`Refused::Memory`]
    /// - 後: 幅に一画素のバイト数を掛けた行と、行に高さを掛けた全体 @test(sake-d2d1-core wic::tests)
    pub const fn lines(self, Size { width, height }: Size<u32>) -> Result<(u32, u32), Refused> {
        let Some(stride) = width.checked_mul(self.bytes()) else { return Err(Refused::Memory) };
        match stride.checked_mul(height) {
            Some(size) => Ok((stride, size)),
            None => Err(Refused::Memory),
        }
    }
}
