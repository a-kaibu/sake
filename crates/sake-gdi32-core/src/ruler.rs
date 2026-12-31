//! 字の並びの大きさを測る書体と、その幅。
//!
//! Windows 実機で測った規則:
//! - 日本語版 Windows の ＭＳ Ｐゴシック は CP932 の文字の幅の和。対応の無い二バイトと、終わりの第一バイトだけは U+30FB の幅。

use sake_kernel32_core::codepage::cp932::{self, Invalid};
use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent};
use sake_winapi::step::Halt;

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{sans_serif, system_face};
use crate::lettering::{Lettering, refused, system_halt, translated};
use crate::logfont::{Font, SystemFace};
use crate::runs::Total;
use crate::typeface::encoding::{Unit, is_trail, units};
use crate::typeface::{sansserif, system};

pub use self::codes::{code_of, system_advance, system_codes};
pub use self::measure::{cell, default_height, is_measured_letter, letter, size, stock};
pub(crate) use self::measure::raster_ends;

mod codes;
mod measure;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// CP932 の対応の無いバイトが置き換わる文字 (U+30FB)。
const REPLACEMENT: u16 = 0x30FB;

/// 字の幅を測る書体: 機械のフォントの面かビットマップの書体。
#[derive(Clone, Copy)]
pub(crate) enum Ruler<'a> {
    /// 機械のフォントの面と論理フォント。
    System(SystemFace, &'a Font),
    /// ビットマップの書体。
    Raster,
}

/// CP932 の文字の単位 `unit` (ASCII でない) の Unicode の符号位置。
///
/// # 契約
/// - 拒む: 測っていない単位 (第一バイト 0x85-0x87 と 0xEB 以上、第二バイトの範囲の外 (0x7F は測った)、0x80・0xA0・0xFD 以上の一バイト) は `None`
/// - 後: 対応の文字。対応の無い組と、第一バイトだけの終わりは U+30FB @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
fn japanese_code(unit: Unit) -> Option<u32> {
    let first = unit.first();
    let decoded = match unit.trail() {
        Some(trail) if is_measured_pair(first, trail) => cp932::decode(&[first, trail], Invalid::Fail),
        None if is_measured_lead(first) => return Some(u32::from(REPLACEMENT)),
        None if matches!(first, 0xA1..=0xDF) => cp932::decode(&[first], Invalid::Fail),
        Some(_) | None => return None,
    };
    let found = decoded.ok().and_then(|units| units.first().copied());
    Some(u32::from(found.absent(Absent::Empty, REPLACEMENT)))
}

/// 幅を測った第一バイトか。
///
/// # 契約
/// - 後: 0x81-0x84・0x88-0x9F・0xE0-0xEA なら真 @kani(gdi_extent_measured_pair)
const fn is_measured_lead(first: u8) -> bool {
    matches!(first, 0x81..=0x84 | 0x88..=0x9F | 0xE0..=0xEA)
}

/// 幅を測った二バイトの組か。
///
/// # 契約
/// - 後: [`is_measured_lead`] と 0x40 から 0xFC の組なら真 @kani(gdi_extent_measured_pair)
const fn is_measured_pair(first: u8, trail: u8) -> bool {
    is_measured_lead(first) && (is_trail(trail) || trail == 0x7F)
}

impl<'a> Ruler<'a> {
    /// DC に選んだフォントの測り方。
    ///
    /// # 契約
    /// - 拒む: 測っていない形のビットマップの書体と、文字の間隔のある DC は UnmeasuredSystemFont の `End`
    /// - 後: 機械のフォントかビットマップの書体の測り方。他のフォントは `None` @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
    pub(crate) fn of(fonts: &'a dyn Lettering, dc: u32) -> Result<Option<Self>, Halt> {
        translated(fonts, dc)?;
        let ruler = if let Some((face, logical)) = system_face(fonts, dc) {
            Ruler::System(face, logical)
        } else if let Some(logical) = sans_serif(fonts, dc) {
            if !sansserif::is_measured(logical) {
                return Err(refused(Gdi32Case::UnmeasuredSystemFont));
            }
            Ruler::Raster
        } else {
            return Ok(None);
        };
        if fonts.state(Hgdi(dc)).ok_or_else(|| refused(Gdi32Case::NotDc))?.attributes.extra() != 0 {
            return Err(refused(Gdi32Case::UnmeasuredSystemFont));
        }
        Ok(Some(ruler))
    }

    /// 文字の列の高さと平均の幅 (tmHeight と tmAveCharWidth)。
    ///
    /// # 契約
    /// - 拒む: 機械のフォントの [`system::metrics`] の拒むもの
    /// - 後: 高さと平均の幅 @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
    fn cell(&self, fonts: &dyn Lettering) -> Result<(i32, i32), Halt> {
        match *self {
            Ruler::System(face, logical) => {
                let found = system::metrics(fonts.files(), face, logical).map_err(system_halt)?;
                Ok((found.height, found.average))
            }
            Ruler::Raster => Ok((sansserif::HEIGHT, sansserif::AVERAGE)),
        }
    }

    /// 制御文字の幅の表での大きさと合成の太字。
    ///
    /// # 契約
    /// - 拒む: 機械のフォントの [`system::japanese::japanese_scale`] の拒むもの
    /// - 後: 機械のフォントは em の画素の数と合成の太字、ビットマップの書体は 0 と偽 @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
    fn scale(&self, fonts: &dyn Lettering) -> Result<(u32, bool), Halt> {
        match *self {
            Ruler::System(face, logical) => system::japanese::japanese_scale(fonts.files(), face, logical).map_err(system_halt),
            Ruler::Raster => Ok((0, false)),
        }
    }

    /// 文字の列の高さ (tmHeight)。
    ///
    /// # 契約
    /// - 拒む: 機械のフォントの [`system::height`] の拒むもの
    /// - 後: 高さ @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
    fn height(&self, fonts: &dyn Lettering) -> Result<i32, Halt> {
        match *self {
            Ruler::System(face, logical) => system::height(fonts.files(), face, logical).map_err(system_halt),
            Ruler::Raster => Ok(sansserif::HEIGHT),
        }
    }

    /// ANSI の字の並び `bytes` の幅。
    ///
    /// # 契約
    /// - 拒む: 制御文字は ControlCharacter、測っていない文字は NonAsciiCharacter、機械のフォントの拒むもの、溢れは TooWide
    /// - 後: 文字の幅の和 (機械のフォントは CP932 の文字か [`system_codes`] の文字、ビットマップの書体はバイト) @test(sake::guests japan::wiztext::the_japanese_host_matches_windows) @test(sake::guests sysfont::the_default_host_matches_windows)
    pub(crate) fn width(&self, fonts: &dyn Lettering, bytes: &[u8]) -> Result<i32, Halt> {
        let too_wide = || refused(Gdi32Case::TooWide);
        let mut width = Total::default();
        match *self {
            Ruler::System(face, logical) if face.code_page == CodePage::Japanese => {
                let mut rest = units(bytes);
                while let Some(unit) = rest.read() {
                    let advance = if unit.first().is_ascii() {
                        system_advance(fonts.files(), face, logical, u32::from(unit.first()))?
                    } else {
                        let code = japanese_code(unit).ok_or_else(|| refused(Gdi32Case::NonAsciiCharacter))?;
                        system::advance(fonts.files(), face, logical, code).map_err(system_halt)?
                    };
                    width = width.plus(advance).ok_or_else(too_wide)?;
                }
            }
            Ruler::System(face, logical) => return western_width(fonts.files(), face, logical, bytes),
            Ruler::Raster => {
                for &byte in bytes {
                    width = width.plus(raster_width(byte)?).ok_or_else(too_wide)?;
                }
            }
        }
        Ok(width.0)
    }
}

/// 1252 で動くプロセスの、機械のフォント `logical` での `bytes` の幅。
///
/// # 契約
/// - 拒む: [`system_codes`] と [`system::advance`] の拒むもの、溢れは TooWide
/// - 後: 文字の送り幅の和 @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests sysfont::the_default_host_matches_windows)
fn western_width(files: &[sake_font::sysface::FontFile], face: SystemFace, logical: &Font, bytes: &[u8]) -> Result<i32, Halt> {
    let mut width = Total::default();
    for code in system_codes(files, face, logical, bytes)? {
        let advance = system::advance(files, face, logical, code).map_err(system_halt)?;
        width = width.plus(advance).ok_or_else(|| refused(Gdi32Case::TooWide))?;
    }
    Ok(width.0)
}

/// ビットマップの書体のバイト `byte` の幅。
///
/// # 契約
/// - 拒む: 制御文字は ControlCharacter (0x7F は測った)、他の測っていないバイトは NonAsciiCharacter
/// - 後: [`sansserif::advance`] の幅 @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
fn raster_width(byte: u8) -> Result<i32, Halt> {
    let case = if byte.is_ascii_control() { Gdi32Case::ControlCharacter } else { Gdi32Case::NonAsciiCharacter };
    sansserif::advance(byte).ok_or_else(|| refused(case))
}
