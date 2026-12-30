//! 領域を塗る関数: `FillRgn`・`PaintRgn`・`InvertRgn`・`FrameRgn` (guest/gdirgn2.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::Size;
use sake_raster::geom::Point;
use sake_winapi::args::{Extent, Hbrush, Hdc, Hrgn};
use sake_winapi::step::{Answer, Halt};

use super::{Clipping, Table, current, refused, shift};
use crate::brushing::{fill, paint};
use crate::canvas::{Target, target, undrawable};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::figures::frame_of;
use crate::surface::{Area, Region};
use crate::tools::Brush;

/// PATCOPY の番号。
const PATCOPY: u8 = 0xF0;

/// 描画の途中のメモリの障害は、呼んだ側の access violation でなく内部の不変条件の違反。
const fn drawn(halt: Halt) -> Halt {
    match halt {
        Halt::Fault(_) => Halt::Broken(Broken::State("描画のメモリの障害")),
        other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_)) => other,
    }
}

/// 描く先と、塗る領域。
struct Painted {
    target: Target,
    region: Region,
}

/// DC か領域が NULL なら `None`。
fn painted(table: &dyn Table, dc: Hdc, region: Hrgn) -> Result<Option<Painted>, Halt> {
    if dc.0 == 0 || region.0 == 0 {
        return Ok(None);
    }
    let held = current(table, dc)?;
    if let Some(case) = undrawable(held, table.standard_space()) {
        return Err(refused(case));
    }
    let target = target(table, held).map_err(drawn)?;
    let region = table.region(Hgdi(region.0)).ok_or_else(|| refused(Gdi32Case::NotRegion))?.points().clone();
    Ok(Some(Painted { target, region }))
}

/// DC が受け取る i32 の範囲に収めた論理座標。
fn logical_coord(value: i64) -> Result<i32, Halt> {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).map_err(|_| Halt::Broken(Broken::State("領域の座標")))
}

/// 描き始める前に領域の全矩形を装置座標に変換する。
fn device_areas(by: Point<i64>, region: &Region) -> Result<Vec<Area>, Halt> {
    let mut out = Vec::with_capacity(region.areas().len());
    for area in region.areas() {
        let first = crate::measures::displaced(Point { x: logical_coord(area.left)?, y: logical_coord(area.top)? }, by);
        let second = crate::measures::displaced(Point { x: logical_coord(area.right)?, y: logical_coord(area.bottom)? }, by);
        out.push(Area { left: first.x, top: first.y, right: second.x, bottom: second.y });
    }
    Ok(out)
}

/// `areas` をブラシで PATCOPY する。
fn filled(lent: &mut Clipping<'_>, target: &Target, areas: &[Area], brush: Brush) -> Result<(), Halt> {
    for area in areas {
        let clipped = target.clip.intersect(*area);
        fill(lent.table, &mut lent.guest, target, &clipped, brush, PATCOPY).map_err(drawn)?;
    }
    Ok(())
}

/// 指定したブラシ、指定がなければ選択中のブラシで領域を PATCOPY して 1。DC か領域が NULL なら 0。
fn fill_region(mut lent: Clipping<'_>, (dc, region): (Hdc, Hrgn), brush: Option<Hgdi>) -> Result<Answer, Halt> {
    let Some(Painted { target, region }) = painted(lent.table, dc, region)? else {
        return Ok(Answer::new(0));
    };
    let brush = match brush {
        Some(handle) => lent.table.brush_on(&target.dc, handle).ok_or_else(|| refused(Gdi32Case::NotBrush))?,
        None => lent.table.brush_on(&target.dc, target.dc.brush).ok_or(Halt::Broken(Broken::State("DC のブラシが無い")))?,
    };
    let areas = device_areas(shift(&target.dc)?, &region)?;
    filled(&mut lent, &target, &areas, brush)?;
    Ok(Answer::new(1))
}

/// `FillRgn`: 領域の矩形を装置の座標にし、ブラシで PATCOPY して 1。NULL なら 0。
///
/// # Errors
///
/// 描けない DC、領域でないハンドル、ブラシでないハンドル、平行移動でない写像。
pub fn fill_rgn(lent: Clipping<'_>, (dc, region, brush): (Hdc, Hrgn, Hbrush)) -> Result<Answer, Halt> {
    fill_region(lent, (dc, region), Some(Hgdi(brush.0)))
}

/// `PaintRgn`: 領域を DC の選んであるブラシで PATCOPY して 1。NULL なら 0。
///
/// # Errors
///
/// 描けない DC、領域でないハンドル、平行移動でない写像。
pub fn paint_rgn(lent: Clipping<'_>, (dc, region): (Hdc, Hrgn)) -> Result<Answer, Halt> {
    fill_region(lent, (dc, region), None)
}

/// `InvertRgn`: 領域の画素を反転して 1。NULL なら 0。
///
/// # Errors
///
/// 描けない DC、領域でないハンドル、平行移動でない写像。
pub fn invert_rgn(mut lent: Clipping<'_>, (dc, region): (Hdc, Hrgn)) -> Result<Answer, Halt> {
    let Some(Painted { target, region }) = painted(lent.table, dc, region)? else {
        return Ok(Answer::new(0));
    };
    for area in device_areas(shift(&target.dc)?, &region)? {
        for &part in target.clip.intersect(area).areas() {
            paint(lent.table, &mut lent.guest, &target.pixels, part, |_, _, old| Ok::<u32, Halt>(!old), drawn)?;
        }
    }
    Ok(Answer::new(1))
}

/// `FrameRgn`: 領域の縁をブラシで塗って 1。縁は領域の画素で、左右 w・上下 h 以内の近傍に領域の外があるもの。NULL なら 0。
///
/// # Errors
///
/// 描けない DC、領域でないハンドル、ブラシでないハンドル、中空のブラシ、平行移動でない写像。
pub fn frame_rgn(mut lent: Clipping<'_>, (dc, region, brush, width, height): (Hdc, Hrgn, Hbrush, Extent, Extent)) -> Result<Answer, Halt> {
    let Some(Painted { target, region }) = painted(lent.table, dc, region)? else {
        return Ok(Answer::new(0));
    };
    let brush = lent.table.brush_on(&target.dc, Hgdi(brush.0)).ok_or_else(|| refused(Gdi32Case::NotBrush))?;
    if matches!(brush, Brush::Hollow) {
        return Err(refused(Gdi32Case::RopWithHollowBrush));
    }
    let frame = frame_of(&region, Size { width: i64::from(width.0), height: i64::from(height.0) });
    let areas = device_areas(shift(&target.dc)?, &frame)?;
    filled(&mut lent, &target, &areas, brush)?;
    Ok(Answer::new(1))
}
