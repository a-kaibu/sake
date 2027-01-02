//! 描く関数の入り口: DC の描く先と、`PatBlt` (guest/gdi.golden と guest/patworld.golden)。

pub mod blend;
pub mod dib;
pub mod flood;
pub mod gradient;
pub mod shaped;
pub mod texts;
pub mod transfer;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use sake_geom::FillRule;
use sake_geom::{Point, Size};
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::plane::Patch;
use sake_raster::gdi::scan;
use sake_winapi::args::{Coord, Extent, Hdc, RasterOp};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::canvas::{self, Target, undrawable};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, current, drawn, shift};
use crate::tools::Brush;
use crate::state::DcState;
use crate::surface::{Region, uses_source};
use crate::brushing;

use sake_core::end::Broken;

/// TRUE。
const TRUE: u32 = 1;

/// 写像が平行移動だけの DC の、論理の点 (`x`, `y`) の装置の座標。
pub(crate) fn device_point(target: &Target, x: i32, y: i32) -> Result<Point<i64>, Halt> {
    let by = shift(&target.dc)?;
    Ok(Point { x: i64::from(x).saturating_add(by.x), y: i64::from(y).saturating_add(by.y) })
}

/// DC の選んでいるブラシ。
pub(crate) fn selected_brush(table: &dyn Table, dc: &DcState) -> Result<Brush, Halt> {
    table.brush_on(dc, dc.brush).ok_or(Halt::Broken(Broken::State("DC のブラシが無い")))
}

/// 描く関数が引数のほかに借りるもの。
pub struct Drawing<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 画素を置くゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの幅。
    pub bits: Bits,
}

/// DC `dc` が描く先。既定の 1x1 のビットマップを選んだ DC なら、描ける領域は空。
///
/// # Errors
///
/// DC でないハンドル、描けない設定の DC、画面の DC。
pub fn draw_target(table: &dyn Table, dc: Hdc) -> Result<Target, Halt> {
    target_on(table, current(table, dc)?)
}

/// 状態 `held` の DC が描く先。
///
/// # Errors
///
/// 描けない設定の DC、画面の DC。
pub fn target_on(table: &dyn Table, held: &DcState) -> Result<Target, Halt> {
    if let Some(case) = undrawable(held, table.standard_space()) {
        return Err(Halt::Refused(case.into()));
    }
    canvas::target(table, held)
}

/// ROP の値の三項の番号。
#[must_use]
pub const fn rop_code(rop: u32) -> u8 {
    let [_, _, code, _] = rop.to_le_bytes();
    code
}

/// `PatBlt` が塗る画素のうち、`target` の clip に入るもの ([`Patch`])。
#[must_use]
pub fn patch(target: &Target, bits: Bits, at: Point<i32>, size: Size<i32>) -> Region {
    match Patch::of(target.dc.place().map(), bits, at, size) {
        Patch::Upright(area) => target.clip.intersect(area),
        Patch::Slanted(corners) => target.clip.intersect_region(&Region::of_rows(&scan::polygon_rows(&[corners], FillRule::Alternate, 0..i64::from(target.pixels.layout().height())))),
    }
}

/// `PatBlt`: 論理の矩形を、選んだブラシと転送元を使わない ROP で塗って TRUE。
///
/// # Errors
///
/// 転送元を使う ROP、描けない DC、塗れないブラシと面、読み書きできない帯。
pub fn pat_blt(lent: Drawing<'_>, (dc, x, y, width, height, rop): (Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Answer, Halt> {
    let code = rop_code(rop.0);
    if uses_source(code) {
        return Err(Halt::Refused(Gdi32Case::RopWithSource.into()));
    }
    let target = draw_target(lent.table, dc)?;
    let covered = patch(&target, lent.bits, Point { x: x.0, y: y.0 }, Size { width: width.0, height: height.0 });
    let brush = selected_brush(lent.table, &target.dc)?;
    let mut guest = lent.guest;
    brushing::fill(lent.table, &mut guest, &target, &covered, brush, code).map_err(drawn)?;
    Ok(Answer::new(TRUE))
}
