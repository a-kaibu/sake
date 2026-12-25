//! GetFontLanguageInfo: 選んだフォントの、文字の並べ替えや合成の要る性質の印。
//!
//! 規則は CI の Windows で、詰め幅の表の形を変えた書き手のフォントと機械のフォントを測った (guest/fontlang.golden、docs/measured/gdi32.md)。

use crate::win::gdi32::text::TextDc;
use super::is_stock;
use super::measured::measured_of;
use super::tables::source;
use super::ttf::Reader;
use super::widths::is_no_dc;
use crate::end::End;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::args::Hdc;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// DC でないハンドルの答え (GCP_ERROR)。
const GCP_ERROR: u32 = 0x8000;
/// 輪郭のフォントの印 (FLI_GLYPHS)。
const FLI_GLYPHS: u32 = 0x0004_0000;
/// 詰める字の組のあるフォントの印 (GCP_USEKERNING)。
const GCP_USEKERNING: u32 = 8;

/// 詰め幅の表 `kern` に、詰める字の組があるか。
///
/// # 契約
/// - 拒む: 版 0 でない表と、途中で切れた表は `None`
/// - 後: 形 0 の最初の副表に組があれば真。形 0 の副表が無いか、最初のものが空なら偽 (向きの印は見ない) @kani(gdi_kerning_listed) @test(sake::guests fontlang::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数は表だけ
fn listed(kern: &Reader<'_>) -> Option<bool> {
    if kern.u16(0)? != 0 {
        return None;
    }
    let mut at = 4usize;
    for _ in 0..kern.u16(2)? {
        let [_, format] = kern.u16(at.checked_add(4)?)?.to_le_bytes();
        if format == 0 {
            return Some(kern.u16(at.checked_add(6)?)? != 0);
        }
        at = at.checked_add(usize::from(kern.u16(at.checked_add(2)?)?))?;
    }
    Some(false)
}

/// `dc` に選んだフォントの、文字の並べ替えや合成の要る性質の印。
///
/// # 契約
/// - 拒む: 932 の SYSTEM_FONT、MS Shell Dlg 2 と名前の結べないフォント、[`listed`] の拒む詰め幅の表なら `End`
/// - 後: DC でないハンドルは GCP_ERROR、1252 の SYSTEM_FONT は 0、測ったフォントは測った印、他の輪郭のフォントは FLI_GLYPHS と、[`listed`] が真なら GCP_USEKERNING @test(sake::guests fontlang::the_default_host_matches_windows) @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests dxfont_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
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
        Some(kern) => listed(&kern).ok_or(unmeasured)?,
        None => false,
    };
    Ok(if kerned { FLI_GLYPHS | GCP_USEKERNING } else { FLI_GLYPHS })
}

/// GetFontLanguageInfo: 選んだフォントの、文字の並べ替えや合成の要る性質の印。
///
/// # 契約
/// - 拒む: [`language_marks`] の拒むもの
/// - 後: [`language_marks`] の印。最後のエラーは変えない @test(sake::guests fontlang::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(super) fn get_font_language_info(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    language_marks(ctx, "GetFontLanguageInfo", dc.0).map(Reply::Return)
}

#[cfg(kani)]
mod proofs;
