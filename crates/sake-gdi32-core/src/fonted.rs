//! DC に選んだフォントと、字の作り方。
//!
//! 字の幅・寸法の関数は、メモリのフォント、機械のフォント、点の文字の標準のフォント、DC を作ったときの SYSTEM_FONT の順に引く。

use sake_core::end::Broken;
use sake_font::sysface::FontFile;
use sake_font::ttf::Ttf;
use sake_winapi::step::Halt;

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::lettering::{Lettering, refused, system_halt, translated};
use crate::logfont::{Bound, Font, SystemFace};
use crate::smooth::{Smooth, Unsmooth};
use crate::state::{Bitmap, DcState, Format, Surface};
use crate::stockraster::Raster;
use crate::surface::Depth;
use crate::typeface::system::{self, Choice, SHIFTJIS_CHARSET, Sized};

mod outline;
#[cfg(test)]
mod tests;
mod values;

pub use values::memfont_halt;

/// 幅を引くフォント。
#[derive(Debug)]
pub enum Fonted<'a> {
    /// メモリのフォント。
    Memory(&'a Ttf, &'a Font),
    /// 機械のフォントと、文字集合が SHIFTJIS_CHARSET か、既定の ANSI コードページ。
    Machine(Sized<'a>, bool),
    /// 点の文字の標準のフォント。
    Raster(&'a Raster),
    /// DC を作ったときの SYSTEM_FONT (ファイルを添えていないので、測った表で答える)。
    Stock,
}

/// DC `dc` に選んだ生きた論理フォント。
///
/// # 契約
/// - 拒む: DC でないか、選んだフォントが生きていなければ `None`
/// - 後: 選んである論理フォント @test(sake::guests dwhdc::the_default_host_matches_windows)
#[must_use]
pub fn selected(fonts: &dyn Lettering, dc: u32) -> Option<&Font> {
    let state = fonts.state(Hgdi(dc))?;
    fonts.font(state.font.handle())
}

/// DC に選んだフォントがビットマップの書体 ([`sansserif`](crate::typeface::sansserif)) に結ぶなら、その論理フォント。
///
/// # 契約
/// - 拒む: 結ばないフォント (DC でないハンドルも) は `None`
/// - 後: ビットマップの書体に結ぶ生きたフォントの論理フォント @test(a_dc_less_table_has_no_font) @test(sake::guests japan::wizfont::the_japanese_host_matches_windows)
#[must_use]
pub fn sans_serif(fonts: &dyn Lettering, dc: u32) -> Option<&Font> {
    selected(fonts, dc).filter(|logical| logical.bound == Bound::Raster)
}

/// DC に選んだフォントがメモリのフォントなら、読んだフォントと論理フォント。
///
/// # 契約
/// - 後: メモリのフォントに対応づいていれば参照、なければ (DC でないハンドルも) `None` @test(a_dc_less_table_has_no_font) @test(sake::guests gdifont::the_default_host_matches_windows)
#[must_use]
pub fn memfont(fonts: &dyn Lettering, dc: u32) -> Option<(&Ttf, &Font)> {
    let logical = selected(fonts, dc)?;
    let registered = fonts.registered(logical.bound_memfont_id()?)?;
    Some((&registered.ttf, logical))
}

/// DC に選んだフォントが機械のフォントの面に結ぶなら、面と論理フォント。
///
/// # 契約
/// - 後: 機械のフォントの面に結ぶ生きたフォントなら面と論理フォント、なければ (DC でないハンドルも) `None` @test(a_dc_less_table_has_no_font) @test(sake::guests sysfont::the_default_host_matches_windows)
#[must_use]
pub fn system_face(fonts: &dyn Lettering, dc: u32) -> Option<(SystemFace, &Font)> {
    let logical = selected(fonts, dc)?;
    match logical.bound {
        Bound::System(face) => Some((face, logical)),
        Bound::Nothing | Bound::Raster | Bound::Memory(_) => None,
    }
}

/// `dc` に選んだ機械のフォントのうち、寸法も表もその面から引けるもの。
///
/// # 契約
/// - 拒む: 寸法と表が別の書体 (Tahoma) の MS Shell Dlg 2
/// - 後: 機械のフォントなら面と論理フォント、他のフォントなら `None` @test(a_dc_less_table_has_no_font) @test(sake::guests textwide::the_default_host_matches_windows)
pub fn own_face(fonts: &dyn Lettering, dc: u32) -> Result<Option<(SystemFace, &Font)>, Halt> {
    match system_face(fonts, dc) {
        Some((face, _)) if face.choice == Choice::Shell => Err(refused(Gdi32Case::UnmeasuredSystemFont)),
        found => Ok(found),
    }
}

/// DC `dc` に選んだ標準のフォントの、点の文字のフォント。
///
/// # 契約
/// - 後: 選んでいる標準のフォントのファイルのフォント、点の文字の標準のフォントでなければ `None` @test(a_dc_less_table_has_no_font) @test(sake::guests stockfont::the_default_host_matches_windows)
#[must_use]
pub fn raster(fonts: &dyn Lettering, dc: u32) -> Option<&Raster> {
    fonts.raster(fonts.state(Hgdi(dc))?.font.handle())
}

/// 既定のフォント (SYSTEM_FONT) が選ばれている DC か。
///
/// # 契約
/// - 拒む: DC でないハンドルは NotDc、他のフォントは NonDefaultFont @test(a_dc_less_table_has_no_font)
pub fn default_font(fonts: &dyn Lettering, dc: u32) -> Result<(), Halt> {
    let state = fonts.state(Hgdi(dc)).ok_or_else(|| refused(Gdi32Case::NotDc))?;
    let stock = fonts.system_font().ok_or(Halt::Broken(Broken::State("標準の SYSTEM_FONT")))?;
    if state.font.handle() != stock {
        return Err(refused(Gdi32Case::NonDefaultFont));
    }
    Ok(())
}

/// `dc` に選んだフォント。
///
/// # 契約
/// - 拒む: DC でないハンドル、平行移動でない写像、MS Shell Dlg 2、名前の結べないフォント、[`machine`] の拒むもの
/// - 後: フォントと大きさ @test(a_dc_less_table_has_no_font) @test(sake::guests textwide::the_default_host_matches_windows)
pub fn fonted(fonts: &dyn Lettering, dc: u32) -> Result<Fonted<'_>, Halt> {
    translated(fonts, dc)?;
    if let Some((ttf, logical)) = memfont(fonts, dc) {
        return Ok(Fonted::Memory(ttf, logical));
    }
    let Some((face, logical)) = own_face(fonts, dc)? else {
        if let Some(raster) = raster(fonts, dc) {
            return Ok(Fonted::Raster(raster));
        }
        default_font(fonts, dc)?;
        return Ok(Fonted::Stock);
    };
    machine(fonts.files(), face, logical)
}

/// 論理フォント `logical` の結んだ機械のフォントの面。
///
/// # 契約
/// - 拒む: [`system::sized`] の拒む形のフォント
/// - 後: 面の大きさと、文字集合が SHIFTJIS_CHARSET か @test(a_dc_less_table_has_no_font) @test(sake::guests textwide::the_default_host_matches_windows)
pub fn machine<'a>(files: &'a [FontFile], face: SystemFace, logical: &Font) -> Result<Fonted<'a>, Halt> {
    let found = system::sized(files, face, logical).map_err(system_halt)?;
    let shiftjis = system::charset(logical.charset(), face.code_page) == Some(SHIFTJIS_CHARSET);
    Ok(Fonted::Machine(found, shiftjis))
}

/// DC の状態 `state` の面が、1 画素 16 ビット以上か。
fn is_deep(fonts: &dyn Lettering, state: &DcState) -> bool {
    match state.surface() {
        Surface::Window(_) | Surface::Frame(_) | Surface::Screen => true,
        Surface::Bitmap(bitmap) => match fonts.bitmap(bitmap) {
            Some(Bitmap::Dib(dib)) => matches!(dib.layout.depth(), Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32),
            Some(Bitmap::Device(device)) => matches!(device.format, Format::Screen),
            Some(Bitmap::Artwork(_)) => true,
            Some(Bitmap::Default) | None => false,
        },
    }
}

/// DC `dc` に選んだフォントの、今の字の作り方。
///
/// # 契約
/// - 拒む: DC でないか生きたフォントでなければ [`Unsmooth::Unmeasured`]、[`Smooth::of`] の拒むもの
/// - 後: 品質と面の深さ (画面とウィンドウと、画面と同じ装置のビットマップと、読み込んだ絵のビットマップと、16 ビット以上の DIB は深い) と、選んでから ClearType で使ったかで決まる [`Smooth::of`] @test(a_dc_less_table_has_no_font) @test(sake::guests textkeep::the_default_host_matches_windows) @test(sake::guests textink::the_default_host_matches_windows)
pub fn smooth_of(fonts: &dyn Lettering, dc: u32) -> Result<Smooth, Unsmooth> {
    let state = fonts.state(Hgdi(dc)).ok_or(Unsmooth::Unmeasured)?;
    let logical = fonts.font(state.font.handle()).ok_or(Unsmooth::Unmeasured)?;
    Smooth::of(logical.quality(), is_deep(fonts, state), state.font.trace)
}
