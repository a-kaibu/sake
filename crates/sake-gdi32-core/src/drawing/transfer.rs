//! 画面の間の転送: `BitBlt`・`StretchBlt` (guest/gdi.golden・guest/patworld.golden・guest/gdistr.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::{Point, Size};
use sake_winapi::args::{Coord, Extent, Hdc, RasterOp};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::dib::Blitting;
use super::texts::{carried, carry};
use super::{device_point, draw_target, patch, rop_code, selected_brush};
use crate::blt::{self, Mix, Placing, Scaled, Source, source_pixels};
use crate::brushing::{self, Pattern};
use crate::canvas::{Pixels, Target};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, current, drawn};
use crate::dc::Hgdi;
use crate::paint::signed_area;
use crate::state::{Bitmap, Surface};
use crate::stretch::Stretch;
use crate::surface::{Area, SRCCOPY, uses_pattern, uses_source};
use crate::transfer::{Move, sized_area};
use crate::windowed::Pane;

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;
/// `COLORONCOLOR`。
const COLORONCOLOR: u32 = 3;

/// 扱わない理由で止まる。
pub(super) fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// DC が、作ったばかりの DC の既定の 1x1 のビットマップを選んでいるか。0 の幅か高さで作るビットマップもこの標準のビットマップになる。
/// DC でなければ `false`。
#[must_use]
pub fn selects_default_bitmap(table: &dyn Table, dc: Hdc) -> bool {
    let Ok(held) = current(table, dc) else { return false };
    let Surface::Bitmap(bitmap) = held.surface() else { return false };
    !matches!(table.bitmap(bitmap), Some(Bitmap::Device(_))) && table.selected_dib(held).is_none()
}

/// 転送元の DC と、その DC から読む画素。
///
/// # Errors
///
/// NULL の DC、描けない DC、既定の 1x1 のビットマップを選んだ DC、ウィンドウの全体の DC。
pub(super) fn source_target(table: &dyn Table, dc: Hdc) -> Result<Target, Halt> {
    if dc.0 == 0 {
        return Err(refused(Gdi32Case::RopWithSourceNullDc));
    }
    let source = draw_target(table, dc)?;
    match source.pixels {
        Pixels::Nowhere { .. } => Err(refused(Gdi32Case::DefaultMonoBitmapSource)),
        Pixels::Window { pane: Pane::Whole(_), .. } => Err(refused(Gdi32Case::WholeWindowRead)),
        Pixels::Guest(_) | Pixels::Window { .. } | Pixels::Device { .. } => Ok(source),
    }
}

/// 論理の矩形: 左上の点と、符号のある幅と高さ。
#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub x: Coord,
    pub y: Coord,
    pub width: Extent,
    pub height: Extent,
}

/// ブリット系の転送の入り口で作るもの: 転送先と転送元の面、矩形、ずらし、パターン。
pub(super) struct Input {
    pub target: Target,
    pub area: Area,
    pub source: Target,
    pub shift: (i64, i64),
    /// 白黒と色の組。
    pub mix: Mix,
    pub pattern: Option<Pattern>,
}

/// ブリット系の転送の入り口の処理: 面と矩形とパターンを作り、白黒と色の組を決める。`with_pattern` が偽ならパターンは使わない。
pub(super) fn input(table: &dyn Table, (dc, placed): (Hdc, Placed), (source_dc, sx, sy): (Hdc, Coord, Coord), with_pattern: bool) -> Result<Input, Halt> {
    let target = draw_target(table, dc)?;
    let at = device_point(&target, placed.x.0, placed.y.0)?;
    let area = signed_area(at, Size { width: placed.width.0, height: placed.height.0 });
    let brush = selected_brush(table, &target.dc)?;
    let source = source_target(table, source_dc)?;
    let mix = blt::mix_of(table, &source, &target)?;
    // 負の幅・高さは転送元の矩形も同じだけ動かすので、画素のずれは二つの点の差のまま (guest/patworld.golden)。
    let from = device_point(&source, sx.0, sy.0)?;
    let shift = Move { to: at, from }.shift();
    let pattern = if with_pattern { brushing::pattern(table, brush, &target)? } else { Some(Pattern::Solid(0)) };
    Ok(Input { target, area, source, shift, mix, pattern })
}

/// ROP の番号を読み、入力を用意する。転送元を使わない番号なら `PatBlt` と同じ画素を塗って `None`。
pub(super) fn entry(table: &mut dyn Table, guest: &mut Guest<'_>, (bits, rop): (sake_raster::gdi::map::Bits, RasterOp), at: (Hdc, Placed), from: (Hdc, Coord, Coord)) -> Result<Option<(u8, Input)>, Halt> {
    let code = rop_code(rop.0);
    let input = input(table, at, from, uses_pattern(code))?;
    if !uses_source(code) {
        let brush = selected_brush(table, &input.target.dc)?;
        let (_, Placed { x, y, width, height }) = at;
        let covered = patch(&input.target, bits, Point { x: x.0, y: y.0 }, Size { width: width.0, height: height.0 });
        brushing::fill(table, guest, &input.target, &covered, brush, code).map_err(drawn)?;
        return Ok(None);
    }
    Ok(Some((code, input)))
}

/// `BitBlt`: 転送元の矩形の画素を ROP で写して TRUE。転送元の DC が既定の 1x1 のビットマップのままなら何も描かない。
///
/// # Errors
///
/// DC でない、負の大きさ、転送元を使う ROP で NULL か DC でない転送元、描けない面とブラシ、読み書きできない帯。
pub fn bit_blt(lent: Blitting<'_>, (dc, x, y, width, height, source_dc, sx, sy, rop): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, RasterOp)) -> Result<Answer, Halt> {
    if uses_source(rop_code(rop.0)) && selects_default_bitmap(lent.table, source_dc) {
        draw_target(lent.table, dc)?;
        return Ok(Answer::new(TRUE));
    }
    let mut guest = Guest::new(&mut *lent.memory, lent.process);
    let Some((code, input)) = entry(lent.table, &mut guest, (lent.bits, rop), (dc, Placed { x, y, width, height }), (source_dc, sx, sy))? else {
        return Ok(Answer::new(TRUE));
    };
    // 中空のブラシでパターンを使う ROP は何も描かずに成功する (guest/hollowfill.golden)。
    let Some(pattern) = &input.pattern else { return Ok(Answer::new(TRUE)) };
    // 裏の画面に描いた文字は、写した先でも読める。
    let moved = if code == SRCCOPY { carried(lent.table, &mut guest, &input.source, (&input.target, input.area), Point { x: input.shift.0, y: input.shift.1 })? } else { Vec::new() };
    let source = Source { pixels: &input.source.pixels, mix: input.mix, shift: input.shift };
    let copied = blt::blit(lent.table, &mut guest, &input.target, input.area, source, (code, pattern)).map_err(drawn)?;
    carry(lent.table, &mut guest, &input.target, moved)?;
    lent.memory.drew(copied);
    Ok(Answer::new(TRUE))
}

/// 伸縮する転送 (`StretchBlt`・`PlgBlt`) が何もしないで返す答え。DC が NULL なら FALSE、幅か高さが 0 か負なら何もせず TRUE
/// (guest/gdistr.golden の zero.width・neg.width)。
#[must_use]
pub const fn nothing_to_stretch(dc: Hdc, width: Extent, height: Extent) -> Option<Answer> {
    if dc.0 == 0 {
        return Some(Answer::new(FALSE));
    }
    if width.0 <= 0 || height.0 <= 0 { Some(Answer::new(TRUE)) } else { None }
}

/// 転送元の矩形 `srect` の画素 (空の矩形なら読まない)。
fn stretched_pixels(table: &mut dyn Table, guest: &mut Guest<'_>, input: &Input, srect: Area, (placing, empty): (Placing, bool)) -> Result<Vec<u32>, Halt> {
    if empty {
        return Ok(Vec::new());
    }
    source_pixels(table, guest, &input.source.pixels, srect, (&input.target.pixels, input.mix, placing)).map_err(drawn)
}

/// `StretchBlt`: 大きさの違う矩形を伸縮して写す (guest/gdistr.golden)。
///
/// 拡大は転送先の画素の真ん中にいちばん近い転送元の画素、縮小は伸縮のモードで畳む。
///
/// # Errors
///
/// `BitBlt` の拒むもの、4 より大きい伸縮の形、白黒と色の混ざった転送、転送元の外の画素、中空のブラシ。
pub fn stretch_blt(lent: Blitting<'_>, (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, rop): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Answer, Halt> {
    if let Some(answer) = nothing_to_stretch(dc, width, height) {
        return Ok(answer);
    }
    let mut guest = Guest::new(&mut *lent.memory, lent.process);
    let Some((code, input)) = entry(lent.table, &mut guest, (lent.bits, rop), (dc, Placed { x, y, width, height }), (source_dc, sx, sy))? else {
        return Ok(Answer::new(TRUE));
    };
    let mode = input.target.dc.attributes.drawing_stretch().map_err(refused)?;
    if mode > 4 {
        return Err(refused(Gdi32Case::StretchModeAbove4));
    }
    if input.mix != Mix::Same && mode != COLORONCOLOR {
        return Err(refused(Gdi32Case::MonoColorBlt));
    }
    let from = device_point(&input.source, sx.0, sy.0)?;
    let size = Size { width: i64::from(swidth.0), height: i64::from(sheight.0) };
    let srect = sized_area(from, size).ok_or(Halt::Broken(Broken::State("転送元の矩形")))?;
    let empty = [width.0, height.0, swidth.0, sheight.0].contains(&0);
    if !empty && srect.intersect(input.source.pixels.layout().bounds()) != srect {
        return Err(refused(Gdi32Case::BltOutsideSourceBitmap));
    }
    let placing = Placing::of_scaled((width.0, height.0) != (swidth.0, sheight.0));
    let pixels = stretched_pixels(lent.table, &mut guest, &input, srect, (placing, empty))?;
    let (dw, dh) = (i64::from(width.0), i64::from(height.0));
    let stretch = Stretch { source: size, target: Size { width: dw, height: dh }, origin: Point { x: input.area.left, y: input.area.top }, mode };
    let pattern = input.pattern.as_ref().ok_or_else(|| refused(Gdi32Case::RopWithHollowBrush))?;
    let job = Scaled { pixels: &pixels, stretch, source: input.source.pixels.layout().depth(), code };
    // 等倍の SRCCOPY は BitBlt と同じに文字の覚えも写す。
    let moved = if code == SRCCOPY && (size.width, size.height) == (dw, dh) && dw > 0 && dh > 0 {
        let (x, y) = Move { to: Point { x: input.area.left, y: input.area.top }, from: Point { x: srect.left, y: srect.top } }.shift();
        carried(lent.table, &mut guest, &input.source, (&input.target, input.area), Point { x, y })?
    } else {
        Vec::new()
    };
    let copied = job.draw(lent.table, &mut guest, &input.target, input.area, pattern).map_err(drawn)?;
    carry(lent.table, &mut guest, &input.target, moved)?;
    lent.memory.drew(copied);
    Ok(Answer::new(TRUE))
}

/// ハンドル `bitmap` のビットマップ。
pub(super) fn bitmap_of(table: &dyn Table, bitmap: u32) -> Option<&Bitmap> {
    table.bitmap(Hgdi(bitmap))
}
