//! GetFontLanguageInfo: 選んだフォントの、文字の並べ替えや合成の要る性質の印。
//!
//! 規則は CI の Windows で、詰め幅の表の形を変えた書き手のフォントと機械のフォントを測った (guest/fontlang.golden、docs/measured/gdi32.md)。

use crate::text::TextDc;
use super::is_stock;
use super::measured::measured_of;
use super::tables::source;
use sake_gdi32_core::lettering::is_no_dc;
use sake::end::End;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hdc;
use sake_gdi32_core::kerning::listed;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// DC でないハンドルの答え (GCP_ERROR)。
const GCP_ERROR: u32 = 0x8000;
/// 輪郭のフォントの印 (FLI_GLYPHS)。
const FLI_GLYPHS: u32 = 0x0004_0000;
/// 詰める字の組のあるフォントの印 (GCP_USEKERNING)。
const GCP_USEKERNING: u32 = 8;

/// `dc` に選んだフォントの、文字の並べ替えや合成の要る性質の印。
///
/// # 契約
/// - 拒む: 932 の SYSTEM_FONT、MS Shell Dlg 2 と名前の結べないフォント、[`kerning::listed`](sake_gdi32_core::kerning::listed) の拒む詰め幅の表なら `End`
/// - 後: DC でないハンドルは GCP_ERROR、1252 の SYSTEM_FONT は 0、測ったフォントは測った印、他の輪郭のフォントは FLI_GLYPHS と、[`kerning::listed`](sake_gdi32_core::kerning::listed) が真なら GCP_USEKERNING @test(sake::guests fontlang::the_default_host_matches_windows) @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests japan::dxfont::the_japanese_host_matches_windows)
fn language_marks(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32) -> Result<u32, End> {
    if let Some(font) = measured_of(ctx, dc) {
        return Ok(font.language);
    }
    if is_no_dc(ctx.dll(), dc) {
        return Ok(GCP_ERROR);
    }
    let unmeasured = unsupported(api, Gdi32Case::UnmeasuredLanguageInfo);
    if is_stock(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?) {
        return match ctx.core().code_page {
            CodePage::Western => Ok(0),
            CodePage::Japanese => Err(unmeasured),
        };
    }
    let kerned = match source(ctx, api, dc)?.table(*b"kern") {
        Some(kern) => listed(kern.bytes).ok_or(unmeasured)?,
        None => false,
    };
    Ok(if kerned { FLI_GLYPHS | GCP_USEKERNING } else { FLI_GLYPHS })
}

/// GetFontLanguageInfo: 選んだフォントの、文字の並べ替えや合成の要る性質の印。
///
/// # 契約
/// - 拒む: [`language_marks`] の拒むもの
/// - 後: [`language_marks`] の印。最後のエラーは変えない @test(sake::guests fontlang::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(super) fn get_font_language_info(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    language_marks(ctx, "GetFontLanguageInfo", dc.0).map(Reply::Return)
}

