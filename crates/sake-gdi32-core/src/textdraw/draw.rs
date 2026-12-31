//! 並べた文字を面に描く: 背景と画素を置き、描いた文字を覚えて、現在の位置を進める。

use sake_geom::{Point, Size};
use sake_kernel32_core::codepage::{CodePage, wide};
use sake_winapi::args::Hdc;
use sake_winapi::step::Halt;

use super::line::laid;
use super::shape::{Laid, Marks, Pace};
use super::{Behind, Opts, Smoothing, Text, Writer, Writing, unseen};
use crate::brushing::{self, solid_raw};
use crate::canvas::{Pixels, Target};
use crate::cases::Gdi32Case;
use crate::clipping::{self, drawn, shift};
use crate::dc::Hgdi;
use crate::drawing::{self, texts};
use crate::lettering::refused;
use crate::logfont::Font;
use crate::state::{DcState, Surface};
use crate::surface::{Area, Depth, Region, Rgb};
use crate::textout::{self, Pixel, Stroke};
use crate::tools::Brush;
use crate::typeface::system;

/// PATCOPY の番号。
const PATCOPY: u8 = 0xF0;

/// DC の状態。DC でなければ `NotDc`。
pub(super) fn state_of(table: &dyn clipping::Table, dc: u32) -> Result<&DcState, Halt> {
    table.dc(Hgdi(dc)).ok_or_else(|| refused(Gdi32Case::NotDc))
}

/// 文字の画素の印 `marks` を、起点 `(ox, oy)` (装置の座標) に色 `color` で、`clip` の中だけに書く。
///
/// # 契約
/// - 拒む: 色が表せない、画素を読み書きできない
/// - 後: 印の画素を色で書くか混ぜる。他の画素は変えない @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 失敗: 前の矩形を書いた後で止まる
fn ink(lent: &mut Writing<'_>, pixels: &Pixels, clip: &Region, marks: &Marks, (ox, oy): (i64, i64), color: Rgb) -> Result<(), Halt> {
    let raw = solid_raw(color, pixels.layout().depth(), pixels.palette()).ok_or_else(|| refused(Gdi32Case::DibEmptyColorTable))?;
    let origin = Point { x: ox, y: oy };
    // クリップの矩形ごとに、灯す画素だけ書く。
    for bounds in clip.areas() {
        if !textout::reaches(marks, bounds, origin) {
            continue;
        }
        brushing::paint(&mut *lent.table, &mut lent.guest, pixels, *bounds, |px, py, old| match textout::stroke_at(marks, Pixel { at: Point { x: i64::from(px), y: i64::from(py) }, origin }) {
            Stroke::Keep => Ok(old),
            Stroke::Ink => Ok(raw),
            Stroke::Mix(levels) => textout::mixed(pixels.layout().depth(), pixels.palette(), color, old, levels).ok_or_else(|| refused(Gdi32Case::SystemTextDepth)),
        }, drawn)?;
    }
    Ok(())
}

/// 面の clip の中の矩形 `area` をブラシ `brush` で塗る。
fn fill(lent: &mut Writing<'_>, target: &Target, area: Area, brush: Brush) -> Result<(), Halt> {
    brushing::fill(&mut *lent.table, &mut lent.guest, target, &target.clip.intersect(area), brush, PATCOPY).map_err(drawn)
}

/// テキスト描画の本体: TextOut と ExtTextOut の共通。
///
/// # 契約
/// - 拒む: 画素を読み書きできない、色が表せない、拡大のある装置、並べられない文字列
/// - 後: 渡した矩形があれば背景の色で塗り、不透明なら文字の範囲も切る矩形の中で塗り、文字の画素を文字の色で書くか混ぜる。TA_UPDATECP なら [`advance`] で位置を移す。既定の 1x1 のビットマップなら [`unseen::pass`] @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
/// - 失敗: 塗った後で止まる
pub(super) fn draw_text(lent: &mut Writing<'_>, dc_handle: u32, at: Point<i64>, text: &Text, opts: &Opts) -> Result<(), Halt> {
    let (attributes, position) = {
        let state = state_of(&*lent.table, dc_handle)?;
        shift(state)?;
        (state.attributes, state.place().logical())
    };
    if state_of(&*lent.table, dc_handle)?.path.records() {
        return Err(refused(Gdi32Case::TextInPath));
    }
    let mut target = drawing::draw_target(&*lent.table, Hdc(dc_handle))?;
    if matches!(target.pixels, Pixels::Nowhere { .. }) {
        return unseen::pass(lent, dc_handle, text, &opts.pace);
    }
    let depth = target.pixels.layout().depth();
    let Laid { end, height, ascent, back, marks } = laid(&*lent.table, dc_handle, text, (attributes.extra(), &opts.pace), depth, Smoothing::Font)?;
    if !text.is_empty() {
        lent.table.text_used(Hgdi(dc_handle), text.trace());
    }
    let align = attributes.align();

    // TA_UPDATECP: 現在の位置から描いて進める (guest/textsys.golden)。
    let from = textout::origin(align, Point { x: position[0], y: position[1] }, at);
    let line = from.y;
    let start = textout::aligned(align, from, Size { width: end.0, height }, ascent);
    // 装置の座標に (原点のずれだけ。拡大は測っていない)。面を借りる子の DC のずれは描く先の写像が持つ。
    let offset = shift(&target.dc)?;
    let pen = textout::shifted(Area { left: start.x, top: start.y, right: start.x, bottom: start.y }, offset);
    let pen = Point { x: pen.left, y: pen.top };

    let clip = match opts.clip {
        Some(area) => target.clip.intersect_region(&Region::rect(textout::shifted(area, offset))),
        None => target.clip.clone(),
    };
    let color = brushing::ink(&*lent.table, &target, attributes.text())?;
    let ground = Brush::Solid(attributes.background());

    if let Some(area) = opts.opaque {
        fill(lent, &target, textout::shifted(area, offset), ground)?;
    }
    target.clip = clip;
    let cell = textout::shifted(back, pen);
    let back = match opts.behind {
        Behind::Own => Some(back),
        Behind::Row(width) => Some(marks.row(Size { width: i64::from(width), height })),
        Behind::Nothing => None,
    };
    if let Some(back) = back.filter(|_| attributes.mode() == 2) {
        fill(lent, &target, textout::shifted(back, pen), ground)?;
    }

    ink(lent, &target.pixels, &target.clip, &marks, (pen.x, pen.y), color)?;

    if !text.is_empty() {
        remember(lent, (dc_handle, target.dc.surface()), &target.pixels, text, target.clip.intersect(cell).areas())?;
    }

    if textout::updates_position(align) {
        advance(lent.table, dc_handle, Point { x: start.x, y: line }, end)?;
    }
    Ok(())
}

/// 描いた文字 `text` を、文字の範囲のうち描けた所 `drawn_areas` を囲む長方形で、描いた面に覚える。
///
/// # 契約
/// - 拒む: DC が無いか、[`texts::remember`] の拒むもの
/// - 後: 描けた所があれば [`texts::remember`] @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
fn remember(lent: &mut Writing<'_>, (dc, surface): (u32, Surface), pixels: &Pixels, text: &Text, drawn_areas: &[Area]) -> Result<(), Halt> {
    let Some(around) = texts::around(drawn_areas) else {
        return Ok(());
    };
    let state = state_of(&*lent.table, dc)?;
    let units = match text {
        Text::Wide(units) => Some(units.clone()),
        Text::Glyphs(_) => None,
        Text::Ansi(bytes) => {
            let charset = lent.table.font(state.font.handle()).map(Font::charset);
            let page = if charset == Some(system::SHIFTJIS_CHARSET) { CodePage::Japanese } else { lent.code_page };
            // 変換できないバイトの列は、グリフの番号と同じく読めない文字にする。
            wide(bytes, page)
        }
    };
    texts::remember(lent.table, &mut lent.guest, (surface, pixels), around, units)
}

/// TA_UPDATECP の DC の現在の位置を、描いた文字列の後へ移す (論理の座標)。
///
/// # 契約
/// - 拒む: 移した位置が 32 ビットに収まらなければ `PositionOutOfRange`
/// - 前: `start` は揃えた後の文字列の左端と、揃える前の縦の位置
/// - 後: [`textout::advanced`] の位置 @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests defdraw::the_default_host_matches_windows)
pub(super) fn advance(table: &mut dyn Writer, dc: u32, start: Point<i64>, end: (i64, i64)) -> Result<(), Halt> {
    if let Some(state) = table.dc_mut(Hgdi(dc)) {
        let [x, y] = state.place().logical();
        let moved = textout::advanced(state.attributes.align(), start, Size { width: end.0, height: end.1 }, Point { x, y });
        let moved = moved.ok_or_else(|| refused(Gdi32Case::PositionOutOfRange))?;
        state.reach([moved.x, moved.y]);
    }
    Ok(())
}

/// 選んだフォントで並べた文字列の、幅・行の高さ・行の上の高さ (user32 のコントロールの文字の置き方)。
///
/// # 契約
/// - 拒む: 並べられない文字列
/// - 後: 文字の進みの和と、行の高さと上の高さ @test(a_null_handle_draws_nothing) @test(sake::guests dxmenu::the_default_host_matches_windows)
pub fn label_size(table: &dyn Writer, dc: u32, text: &[u8]) -> Result<(i64, i64, i64), Halt> {
    let line = laid(table, dc, &Text::Ansi(text.to_vec()), (0, &Pace::Natural), Depth::Rgb32, Smoothing::Font)?;
    Ok((line.end.0, line.height, line.ascent))
}

/// DC `dc` の書体の文字列を、面 `target` の左上 `at` に、背景を塗らずに色 `color` で描く (user32 のコントロールの文字)。
///
/// # 契約
/// - 拒む: 並べられない文字列、書けない画素
/// - 後: 文字の画素だけを書く @test(a_null_handle_draws_nothing) @test(sake::guests dxmenu::the_default_host_matches_windows)
pub fn label(mut lent: Writing<'_>, dc: u32, target: &Target, at: Point<i64>, text: &[u8], (color, smoothing): (Rgb, Smoothing)) -> Result<(), Halt> {
    let line = laid(&*lent.table, dc, &Text::Ansi(text.to_vec()), (0, &Pace::Natural), target.pixels.layout().depth(), smoothing)?;
    ink(&mut lent, &target.pixels, &target.clip, &line.marks, (at.x, at.y), color)
}
