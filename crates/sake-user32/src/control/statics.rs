//! 文字の固定文の、行に分けた絵 ([`super::paint`])。
//!
//! Windows 実機 (guest/ctlwrap.golden): 幅に入らない SS_LEFT・SS_CENTER・SS_RIGHT は DT_WORDBREAK と同じに折り返し、
//! SS_LEFTNOWORDWRAP は DT_EXPANDTABS の DrawText と同じに、行の終わりだけで行を分けて左上から描き、はみ出しは切る。

use sake::end::End;
use sake::run::CodePage;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::drawtext::Metrics;

use super::paint::{API, label, shown};
use super::look::{self, Align, Label, Paints};
use super::{SS_CENTER, SS_NOPREFIX, SS_RIGHT, SS_TYPEMASK};
use sake_user32_core::control::style::SS_LEFTNOWORDWRAP;
use crate::cases::User32Case;
use crate::drawtext::{laid_lines, laid_picture, wrapped_rows};
use crate::syscolor::{Color, rgb};
use crate::{User, needs};

/// 様式 `style` の固定文の揃え方。
///
/// # 契約
/// - 後: SS_CENTER は中央、SS_RIGHT は右、他は左 @test(sake::guests ctlwrap::the_default_host_matches_windows)
pub(super) const fn align(style: u32) -> Align {
    match style & SS_TYPEMASK {
        SS_CENTER => Align::Center,
        SS_RIGHT => Align::Right,
        _ => Align::Left,
    }
}

/// 一行の絵で描けない固定文の絵: 折り返さない固定文と、幅に入らない固定文。他は `None`。
///
/// # 契約
/// - 拒む: [`wrapped_labels`] と [`laid_lines`] の拒むもの、文字にできないバイト
/// - 後: 背景の塗りと行 @test(sake::guests ctlwrap::the_default_host_matches_windows)
pub(super) fn paragraph(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], style: u32, (brush, (width, height)): (Hgdi, (i64, i64))) -> Result<Option<Vec<Op>>, End> {
    let prefix = style & SS_NOPREFIX == 0;
    let whole = Area { left: 0, top: 0, right: width, bottom: height };
    let color = rgb(Color::WindowText);
    if style & SS_TYPEMASK != SS_LEFTNOWORDWRAP {
        let Some(rows) = wrapped_labels(ctx, dc, text, prefix, width)? else { return Ok(None) };
        return Ok(Some(look::paragraph(align(style), whole, &rows, Paints { brush, text: color })));
    }
    let letterless = || unsupported(API, User32Case::ControlTextMarks);
    let code_page = ctx.core().code_page;
    let units = sake::win::kernel32::codepage::wide(text, code_page).ok_or_else(letterless)?;
    let (lines, line) = laid_lines(ctx, dc.0, &units, prefix)?;
    let ascent = needs::text_size(ctx, dc, &[])?.ascent;
    let mut ops = vec![Op::Brush(whole, brush)];
    ops.extend(laid_picture(&lines, whole, sake_user32_core::drawtext::Align::Left, Metrics { height: i64::from(line), ascent }, color, code_page).ok_or_else(letterless)?);
    Ok(Some(ops))
}

/// 幅 `width` に一行で入らない固定文の、折り返した行 (上端と文字) の並び。一行で入れば `None`。
///
/// # 契約
/// - 拒む: 制御文字か下線の印のある文字なら `ControlTextMarks`、932 の折り返し (測っていない) なら `ControlTextLargerThanControl`、
///   [`wrapped_rows`] の拒むもの
/// - 後: DT_WORDBREAK の折り返しの行 @test(sake::guests ctlwrap::the_default_host_matches_windows)
fn wrapped_labels(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], prefix: bool, width: i64) -> Result<Option<Vec<(i64, Label)>>, End> {
    let code_page = ctx.core().code_page;
    let found = shown(text, prefix, code_page);
    if found.text.is_empty() || needs::text_size(ctx, dc, &found.text)?.width <= width {
        return Ok(None);
    }
    if found.marked.is_some() || found.text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let too_large = || unsupported(API, User32Case::ControlTextLargerThanControl);
    let wide = match code_page {
        // 1252 は一バイトが一つの単位なので、行の単位の番号がそのままバイトの番号になる。
        CodePage::Western => sake::win::kernel32::codepage::wide(&found.text, code_page).ok_or_else(too_large)?,
        CodePage::Japanese => return Err(too_large()),
    };
    let width = i32::try_from(width).map_err(|_outside| too_large())?;
    let mut rows = Vec::new();
    for row in wrapped_rows(ctx, dc, &wide, width)? {
        let bytes = found.text.get(row.head..).and_then(|rest| rest.get(..row.text.len())).ok_or(state("折り返した行が文字の外"))?;
        // 折り返した所の空白は一つだけ寄せる幅に数えない: 前に残る空白は数える (Windows 実機 guest/ctlwrap.golden の右寄せと中央)。
        let bytes = bytes.strip_suffix(b" ").absent(Absent::NotFound, bytes);
        rows.push((row.top, label(ctx, dc, bytes, false, (i64::MAX, i64::MAX))?));
    }
    Ok(Some(rows))
}

