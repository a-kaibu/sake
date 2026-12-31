//! ビューポートの背景の深度面: SetBackgroundDepth・2、GetBackgroundDepth・2 と、深度の消去への写し (guest/d3d6part.golden)。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_raster::geom::Point;
use sake_raster::surface::blit::{self, Source, Transfer};
use sake_raster::surface::plane::Rect;

use crate::ddraw::Ddraw;
use crate::ddraw::api::surface;
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::core_of;
use crate::ddraw::transfer::{read_surface_band, write_band};

/// 深度の面 `target` の、ビューポートの範囲 `view` に、背景の深度面 `face` の全体を引き伸ばして写す。`areas` の外は変えない
/// (guest/d3d6part.golden の part)。
pub(super) fn paint(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (face, target): (u32, u32), view: Rect, areas: &[Rect]) -> Result<(), End> {
    let from = core_of(ctx.dll(), face);
    let whole = surface(ctx.dll(), api, from)?.plane.bounds();
    let source = read_surface_band(ctx, api, from, whole)?;
    let target_bounds = surface(ctx.dll(), api, target)?.plane.bounds();
    let Some(rows) = view.overlap(target_bounds) else { return Ok(()) };
    let mut band = read_surface_band(ctx, api, target, rows)?;
    if source.plane.format().bytes() != band.plane.format().bytes() {
        return Err(unsupported(api, DdrawCase::BackgroundDepthFormat));
    }
    blit::stretch(&mut band.bytes, band.plane, Point { x: 0, y: rows.top }, Source { bytes: &source.bytes, plane: source.plane, lead: [0; 3] }, Transfer::plain(whole, view), Some(areas)).ok_or(state("確かめた背景の深度の写しができない"))?;
    write_band(ctx, &band)
}
