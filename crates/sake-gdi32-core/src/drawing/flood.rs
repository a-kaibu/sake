//! `FloodFill` と `ExtFloodFill`: 始めの点から上下左右につながる画素を、選んだブラシと DC の ROP2 で塗る
//! (Windows 実機 guest/floodfill.golden、docs/measured/gdi32.md)。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};
use sake_raster::gdi::Rows;
use sake_winapi::args::{Color, Coord, FloodKind, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::{Drawing, TRUE, selected_brush, target_on};
use crate::brushing::{self, ink};
use crate::canvas::{Pixels, Target, band_of, read};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, drawn};
use crate::colorref::ColorRef;
use crate::dc::Hgdi;
use crate::pixels::placed;
use crate::surface::{Area, Region, from_raw, to_raw};
use crate::tools::Brush;
use crate::windowed::Pane;

use sake_core::end::Broken;

/// FLOODFILLBORDER。
const BORDER: u32 = 0;
/// FLOODFILLSURFACE。
const SURFACE: u32 = 1;

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 大きさ `size` の面の、塗れる画素 `open` (上の行から) のうち、`start` から上下左右につながるものの、行ごとの区間。
///
/// # 契約
/// - 後: `start` が塗れなければ空。他は `start` とつながる塗れる画素の全てで、区間は行ごとに左から並び重ならない @test(the_reached_cells_are_exactly_the_connected_open_ones)
#[must_use]
pub fn reached(open: &[bool], size: Size<usize>, start: Point<usize>) -> Rows {
    let Size { width, height } = size;
    let index = |at: Point<usize>| (at.x < width && at.y < height).then(|| at.y.saturating_mul(width).saturating_add(at.x));
    let mut seen = vec![false; open.len()];
    let mut waiting = vec![start];
    while let Some(at) = waiting.pop() {
        let Some(cell) = index(at) else { continue };
        if open.get(cell) != Some(&true) {
            continue;
        }
        let Some(marked) = seen.get_mut(cell) else { continue };
        if core::mem::replace(marked, true) {
            continue;
        }
        let Point { x, y } = at;
        waiting.push(Point { x: x.saturating_add(1), y });
        waiting.push(Point { x, y: y.saturating_add(1) });
        if let Some(x) = x.checked_sub(1) {
            waiting.push(Point { x, y });
        }
        if let Some(y) = y.checked_sub(1) {
            waiting.push(Point { x, y });
        }
    }
    let mut rows = Rows::new();
    for (y, cells) in (0i64..).zip(seen.chunks(width.max(1))) {
        let mut spans: Vec<(i64, i64)> = Vec::new();
        for (x, marked) in (0i64..).zip(cells) {
            if !marked {
                continue;
            }
            match spans.last_mut() {
                Some(last) if last.1 == x => last.1 = x.saturating_add(1),
                _ => spans.push((x, x.saturating_add(1))),
            }
        }
        if !spans.is_empty() {
            rows.push((y, spans));
        }
    }
    rows
}

/// 塗り方の引数。
struct Flood {
    /// 論理の始めの点。
    at: Point<i32>,
    /// 境の色か地の色。
    color: Color,
    /// 塗り方の番号。
    kind: u32,
}

/// 面の clip の中の画素を囲む矩形。
fn around(clip: &Region) -> Option<Area> {
    clip.areas().iter().copied().reduce(|one, other| Area {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    })
}

/// 矩形 `within` の画素のうち、clip の中で `opens` が真を返す色の画素 (上の行から)。
fn open_cells(table: &mut dyn Table, guest: &mut Guest<'_>, target: &Target, within: Area, color: Color, kind: u32) -> Result<Vec<bool>, Halt> {
    let (depth, palette) = (target.pixels.layout().depth(), target.pixels.palette());
    let wanted = ink(table, target, ColorRef::new(color.0))?;
    let wanted = to_raw(wanted, depth, palette).and_then(|raw| from_raw(raw, depth, palette)).ok_or_else(|| refused(Gdi32Case::DibEmptyColorTable))?;
    let span = |from: i64, to: i64| usize::try_from(to.saturating_sub(from)).map_err(|_| broken("面の外の画素"));
    let coord = |value: i64| u32::try_from(value).map_err(|_| broken("面の外の画素"));
    let width = span(within.left, within.right)?;
    let mut open = vec![false; width.saturating_mul(span(within.top, within.bottom)?)];
    let mut row = Vec::new();
    for part in target.clip.areas() {
        let band = band_of(&target.pixels, *part).map_err(drawn)?;
        let bytes = read(table, guest, &target.pixels, band).map_err(drawn)?;
        for y in part.top..part.bottom {
            band.read_row(&bytes, coord(y)?, coord(part.left)?..coord(part.right)?, &mut row).ok_or_else(|| broken("帯の外の画素"))?;
            let first = span(within.top, y)?.saturating_mul(width).saturating_add(span(within.left, part.left)?);
            for (slot, raw) in open.iter_mut().skip(first).zip(&row) {
                let found = from_raw(*raw, depth, palette).ok_or_else(|| refused(Gdi32Case::PixelOutsideColorTable))?;
                // 境の塗り方は境の色でない画素を、他は色の画素を塗る。
                *slot = (found == wanted) != (kind == BORDER);
            }
        }
    }
    Ok(open)
}

/// 塗って TRUE。始めの点が塗れなければ FALSE。
///
/// NULL_BRUSH の DC と既定のビットマップの DC は、点と色を調べずに TRUE。塗り方が境でも地でもない番号なら、始めの点を色を調べずに
/// 塗り、そこから地の塗り方で広げる。
fn flood(lent: Drawing<'_>, dc: Hdc, Flood { at, color, kind }: Flood) -> Result<Answer, Halt> {
    let Drawing { table, mut guest, bits } = lent;
    let Some(state) = table.dc(Hgdi(dc.0)) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) };
    let target = target_on(table, state)?;
    let brush = selected_brush(table, &target.dc)?;
    if brush == Brush::Hollow || matches!(target.pixels, Pixels::Nowhere { .. }) {
        return Ok(Answer::new(TRUE));
    }
    let start = placed(&target.dc, at, bits)?;
    let Some(within) = around(&target.clip).filter(|_| target.clip.contains(start)) else { return Ok(Answer::new(0)) };
    if matches!(target.pixels, Pixels::Window { pane: Pane::Whole(_), .. }) {
        return Err(refused(Gdi32Case::WholeWindowRead));
    }
    let mut open = open_cells(table, &mut guest, &target, within, color, kind)?;
    let offset = |from: i64, to: i64| usize::try_from(to.saturating_sub(from)).map_err(|_| broken("面の外の画素"));
    let size = Size { width: offset(within.left, within.right)?, height: offset(within.top, within.bottom)? };
    let from = Point { x: offset(within.left, start.x)?, y: offset(within.top, start.y)? };
    let first = from.y.saturating_mul(size.width).saturating_add(from.x);
    let slot = open.get_mut(first).ok_or_else(|| broken("面の外の画素"))?;
    if kind != BORDER && kind != SURFACE {
        *slot = true;
    } else if !*slot {
        return Ok(Answer::new(0));
    }
    let area = Region::of_rows(&reached(&open, size, from)).offset(sake_raster::geom::Point { x: within.left, y: within.top });
    brushing::fill_region(table, &mut guest, &target, &area, brush).map_err(drawn)?;
    Ok(Answer::new(TRUE))
}

/// `ExtFloodFill`: 塗り方 `kind` (FLOODFILLBORDER は境の色まで、FLOODFILLSURFACE は色の続く所) で塗る。
///
/// # Errors
///
/// 描けない DC、写像が回転や傾けを持つ DC、扱わない色とブラシ、ウィンドウの全体の DC。
pub fn ext_flood_fill(lent: Drawing<'_>, (dc, x, y, color, kind): (Hdc, Coord, Coord, Color, FloodKind)) -> Result<Answer, Halt> {
    flood(lent, dc, Flood { at: Point { x: x.0, y: y.0 }, color, kind: kind.0 })
}

/// `FloodFill`: 境の色まで塗る。
///
/// # Errors
///
/// [`ext_flood_fill`] と同じ。
pub fn flood_fill(lent: Drawing<'_>, (dc, x, y, color): (Hdc, Coord, Coord, Color)) -> Result<Answer, Halt> {
    flood(lent, dc, Flood { at: Point { x: x.0, y: y.0 }, color, kind: BORDER })
}
