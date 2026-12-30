//! ビューポートの背景の深度面: SetBackgroundDepth・2、GetBackgroundDepth・2 と、深度の消去への写し (guest/d3d6part.golden)。

pub(crate) use sake_ddraw_core::scene::Backdrop;
use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_raster::geom::Point;
use sake_raster::surface::blit::{self, Source, Transfer};
use sake_raster::surface::plane::Rect;

use super::view::viewport_mut;
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, surface, write_out};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::faces::SurfaceVersion;
use crate::ddraw::refs::{core_of, drop_ref, lend, retain, surface_face};
use crate::ddraw::transfer::{read_surface_band, write_band};

/// 背景の深度面を `face` にして、前に覚えたインターフェイスの参照を一つ手放す。
fn replace(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, face: Option<u32>) -> Result<Reply, End> {
    let viewport = viewport_mut(ctx.dll_mut(), api, this)?;
    let before = viewport.depth;
    viewport.depth = face.map(|face| Backdrop { face });
    if let Some(Backdrop { face }) = before
        && ctx.dll().objects.contains_key(&face)
    {
        drop_ref(ctx, face)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport2・3::SetBackgroundDepth。
pub(in crate::ddraw) fn set_background_depth(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::SetBackgroundDepth";
    if given.0 != 0 {
        surface(ctx.dll(), API, core_of(ctx.dll(), given.0))?;
    }
    replace(ctx, API, this.0, (given.0 != 0).then_some(given.0))
}

/// IDirect3DViewport3::SetBackgroundDepth2。
pub(in crate::ddraw) fn set_background_depth2(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::SetBackgroundDepth2";
    let face = if given.0 == 0 {
        None
    } else {
        let face = surface_face(ctx, API, core_of(ctx.dll(), given.0), SurfaceVersion::First)?;
        retain(ctx, API, face)?;
        Some(face)
    };
    replace(ctx, API, this.0, face)
}

/// 番地 `face` (無ければ NULL) と、有るかを書く。
fn write_answer(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (out, valid): (Va, Va), face: Option<u32>) -> Result<(), End> {
    let word = face.absent(Absent::Unset, 0);
    write_out(ctx, api, out.get(), &word.to_le_bytes())?;
    write_out(ctx, api, valid.get(), &u32::from(face.is_some()).to_le_bytes())
}

/// IDirect3DViewport2・3::GetBackgroundDepth。覚えたインターフェイスを参照を増やさず渡す。
pub(in crate::ddraw) fn get_background_depth(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, valid): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::GetBackgroundDepth";
    let face = viewport_mut(ctx.dll_mut(), API, this.0)?.depth.map(|backdrop| backdrop.face);
    write_answer(ctx, API, (out, valid), face)?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::GetBackgroundDepth2。IDirectDrawSurface4 を参照を一つ増やして渡す。
pub(in crate::ddraw) fn get_background_depth2(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, valid): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::GetBackgroundDepth2";
    let Some(backdrop) = viewport_mut(ctx.dll_mut(), API, this.0)?.depth else {
        write_answer(ctx, API, (out, valid), None)?;
        return Ok(Reply::Return(DD_OK));
    };
    let face = surface_face(ctx, API, core_of(ctx.dll(), backdrop.face), SurfaceVersion::Fourth)?;
    lend(ctx, API, out.get(), face)?;
    write_out(ctx, API, valid.get(), &1u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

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
