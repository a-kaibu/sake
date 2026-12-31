//! GetFontLanguageInfo: 選んだフォントの、文字の並べ替えや合成の要る性質の印。
//!
//! 規則は CI の Windows で、詰め幅の表の形を変えた書き手のフォントと機械のフォントを測った (guest/fontlang.golden、docs/measured/gdi32.md)。

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::Hdc;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::kerning::listed;
use crate::lettering::{Lettered, is_no_dc, is_stock, refused, source};
use crate::measured;

#[cfg(test)]
mod tests;

/// DC でないハンドルの答え (GCP_ERROR)。
const GCP_ERROR: u32 = 0x8000;
/// 輪郭のフォントの印 (FLI_GLYPHS)。
const FLI_GLYPHS: u32 = 0x0004_0000;
/// 詰める字の組のあるフォントの印 (GCP_USEKERNING)。
const GCP_USEKERNING: u32 = 8;

/// GetFontLanguageInfo: DC でないハンドルは GCP_ERROR、1252 の SYSTEM_FONT は 0、測ったフォントは測った印、他の輪郭のフォントは
/// FLI_GLYPHS と、[`kerning::listed`](crate::kerning::listed) が真なら GCP_USEKERNING。最後のエラーは変えない。
///
/// # Errors
///
/// 932 の SYSTEM_FONT、MS Shell Dlg 2 と名前の結べないフォント、[`kerning::listed`](crate::kerning::listed) の拒む詰め幅の表。
pub fn get_font_language_info(lent: Lettered<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if let Some(font) = measured::selected(lent.fonts, dc.0, lent.code_page) {
        return Ok(Answer::new(font.language));
    }
    if is_no_dc(lent.fonts, dc.0) {
        return Ok(Answer::new(GCP_ERROR));
    }
    let unmeasured = || refused(Gdi32Case::UnmeasuredLanguageInfo);
    if is_stock(lent.fonts, dc.0)? {
        return match lent.code_page {
            CodePage::Western => Ok(Answer::new(0)),
            CodePage::Japanese => Err(unmeasured()),
        };
    }
    let kerned = match source(lent.fonts, dc.0)?.table(*b"kern") {
        Some(kern) => listed(kern.bytes).ok_or_else(unmeasured)?,
        None => false,
    };
    Ok(Answer::new(if kerned { FLI_GLYPHS | GCP_USEKERNING } else { FLI_GLYPHS }))
}
