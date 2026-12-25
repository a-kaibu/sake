//! 既定の 1x1 のビットマップを選んだ DC への文字の描画。Windows は成功を返し、画素を変えず、TA_UPDATECP の位置だけを進める
//! (guest/defdraw.golden)。

use crate::win::gdi32::text::TextDc;
use super::laid::Pace;
use super::{Smoothing, Text, advance, aligned, laid};
use crate::end::End;
use crate::run::CodePage;
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::surface::Depth;
use crate::win::gdi32::text::{memfont_of, metrics, raster_of, sysfont_of};
use crate::win::gdi32::Gdi;

/// 画素の残らない DC に文字列を描く。
///
/// # 契約
/// - 拒む: TA_UPDATECP の DC で [`end_of`] の拒むものなら `End`
/// - 後: 画素は変えない。TA_UPDATECP なら [`advance`] で位置を移す @test(sake::guests defdraw::the_default_host_matches_windows) @test(sake::guests textkeep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (DC でなければ拒む)
pub(super) fn pass(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, text: &Text, pace: &Pace) -> Result<(), End> {
    let state = dc_ref_of(ctx.dll(), api, dc)?;
    let (attributes, position) = (state.attributes, state.place.logical());
    let moves = attributes.align & 1 != 0;
    let end = if moves { end_of(ctx.dll(), api, dc, text, (attributes.extra, pace), ctx.core().code_page)? } else { (0, 0) };
    if !text.is_empty() {
        ctx.dll_mut().text_used(dc, text.trace());
    }
    if moves {
        let [x, line] = position.map(i64::from);
        let (x, _) = aligned(attributes.align, x, line, end.0, 0, 0);
        advance(ctx.dll_mut(), api, dc, (x, line), end)?;
    }
    Ok(())
}

/// 並べた文字列の最後のペンの、起点からの横と縦の位置。
///
/// # 契約
/// - 拒む: [`laid`] の拒むもの。UTF-16 の文字列とファイルを添えていない SYSTEM_FONT は、文字の幅のほかの進み・文字の間隔・グリフの番号と、点の文字のフォントの [`Raster::unit_step`](super::super::raster::Raster::unit_step) の拒む文字と、ファイルが無ければ 1252 か ASCII でない文字なら `DrawNonMemoryFont`
/// - 後: 画素のある面に描くときと同じ位置で、SYSTEM_FONT は文字の幅の和 @test(sake::guests defdraw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (足すだけ)
fn end_of(gdi: &Gdi, api: &'static str, dc: u32, text: &Text, (extra, pace): (i32, &Pace), code_page: CodePage) -> Result<(i64, i64), End> {
    if memfont_of(gdi, TextDc::new(gdi, api, dc)?).is_some() || sysfont_of(gdi, TextDc::new(gdi, api, dc)?).is_some() || raster_of(gdi, TextDc::new(gdi, api, dc)?).is_some() && matches!(text, Text::Ansi(_)) {
        return Ok(laid(gdi, api, dc, text, (extra, pace), Depth::Rgb32, Smoothing::Font)?.end);
    }
    let refuse = || unsupported(api, Gdi32Case::DrawNonMemoryFont);
    let units: Vec<u16> = match text {
        Text::Ansi(bytes) => bytes.iter().copied().map(u16::from).collect(),
        Text::Wide(units) => units.clone(),
        Text::Glyphs(_) => return Err(refuse()),
    };
    super::super::default_font(gdi, api, TextDc::new(gdi, api, dc)?)?;
    if extra != 0 || *pace != Pace::Natural {
        return Err(refuse());
    }
    let mut width = 0i64;
    for unit in units {
        let step = match (raster_of(gdi, TextDc::new(gdi, api, dc)?), code_page) {
            (Some(raster), _) => raster.unit_step(unit, false).map_err(|_| refuse())?,
            (None, CodePage::Western) => return Err(refuse()),
            (None, CodePage::Japanese) => metrics::charcode_width(u32::from(unit)).filter(|_| (0x20..=0x7E).contains(&unit)).map(i64::from).ok_or_else(refuse)?,
        };
        width = width.saturating_add(step);
    }
    Ok((width, 0))
}
