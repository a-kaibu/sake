//! 既定の 1x1 のビットマップを選んだ DC への文字の描画。Windows は成功を返し、画素を変えず、TA_UPDATECP の位置だけを進める
//! (guest/defdraw.golden)。

use sake_geom::{Point, Size};
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::step::Halt;

use super::draw::{advance, state_of};
use super::line::laid;
use super::shape::Pace;
use super::{Smoothing, Text, Writer, Writing};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted;
use crate::lettering::{refused, translated};
use crate::runs::Pen;
use crate::surface::Depth;
use crate::textout;
use crate::typeface::metrics;

/// 画素の残らない DC に文字列を描く。
///
/// # 契約
/// - 拒む: TA_UPDATECP の DC で [`end_of`] の拒むものなら `End`
/// - 後: 画素は変えない。TA_UPDATECP なら [`advance`] で位置を移す @test(sake::guests defdraw::the_default_host_matches_windows) @test(sake::guests textkeep::the_default_host_matches_windows)
pub(super) fn pass(lent: &mut Writing<'_>, dc: u32, text: &Text, pace: &Pace) -> Result<(), Halt> {
    let state = state_of(&*lent.table, dc)?;
    let (attributes, position) = (state.attributes, state.place().logical());
    let moves = textout::updates_position(attributes.align());
    let end = if moves { end_of(&*lent.table, dc, text, (attributes.extra(), pace), lent.code_page)? } else { (0, 0) };
    if !text.is_empty() {
        lent.table.text_used(Hgdi(dc), text.trace());
    }
    if moves {
        let [x, line] = position.map(i64::from);
        let start = textout::aligned(attributes.align(), Point { x, y: line }, Size { width: end.0, height: 0 }, 0);
        advance(lent.table, dc, Point { x: start.x, y: line }, end)?;
    }
    Ok(())
}

/// 並べた文字列の最後のペンの、起点からの横と縦の位置。
///
/// # 契約
/// - 拒む: [`laid`] の拒むもの。UTF-16 の文字列とファイルを添えていない SYSTEM_FONT は、文字の幅のほかの進み・文字の間隔・グリフの番号と、点の文字のフォントの [`Raster::unit_step`](crate::stockraster::Raster::unit_step) の拒む文字と、ファイルが無ければ 1252 か ASCII でない文字なら `DrawNonMemoryFont`
/// - 後: 画素のある面に描くときと同じ位置で、SYSTEM_FONT は文字の幅の和 @test(sake::guests defdraw::the_default_host_matches_windows)
fn end_of(fonts: &dyn Writer, dc: u32, text: &Text, (extra, pace): (i32, &Pace), code_page: CodePage) -> Result<(i64, i64), Halt> {
    translated(fonts, dc)?;
    if fonted::memfont(fonts, dc).is_some() || fonted::system_face(fonts, dc).is_some() || fonted::raster(fonts, dc).is_some() && matches!(text, Text::Ansi(_)) {
        return Ok(laid(fonts, dc, text, (extra, pace), Depth::Rgb32, Smoothing::Font)?.end);
    }
    let refuse = || refused(Gdi32Case::DrawNonMemoryFont);
    let units: Vec<u16> = match text {
        Text::Ansi(bytes) => bytes.iter().copied().map(u16::from).collect(),
        Text::Wide(units) => units.clone(),
        Text::Glyphs(_) => return Err(refuse()),
    };
    fonted::default_font(fonts, dc)?;
    if extra != 0 || *pace != Pace::Natural {
        return Err(refuse());
    }
    let mut pen = Pen::default();
    for unit in units {
        let step = match (fonted::raster(fonts, dc), code_page) {
            (Some(raster), _) => raster.unit_step(unit, false).map_err(|_| refuse())?,
            (None, CodePage::Western) => return Err(refuse()),
            (None, CodePage::Japanese) => metrics::charcode_width(u32::from(unit)).filter(|_| (0x20..=0x7E).contains(&unit)).map(i64::from).ok_or_else(refuse)?,
        };
        pen = pen.plus(step).ok_or_else(refuse)?;
    }
    Ok((pen.0, 0))
}
