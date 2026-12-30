//! ビューポートの光源。

use super::*;

/// IDirect3DViewport3::AddLight。既にどれかのビューポートに付いていれば D3DERR_LIGHTHASVIEWPORT。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn add_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, lamp): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::AddLight";
    viewport(ctx.dll(), API, this.0)?;
    let light = crate::ddraw::d3d::matter::light_mut(ctx.dll_mut(), API, lamp.0)?;
    if light.viewport.is_some() {
        return Ok(Reply::Return(D3DERR_LIGHTHASVIEWPORT));
    }
    light.viewport = Some(this.0);
    retain(ctx, API, lamp.0)?;
    viewport_mut(ctx.dll_mut(), API, this.0)?.lights.push(lamp.0);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::DeleteLight。このビューポートの光でなければ D3DERR_LIGHTNOTINTHISVIEWPORT。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn delete_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, lamp): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::DeleteLight";
    let view = viewport_mut(ctx.dll_mut(), API, this.0)?;
    if !view.lights.contains(&lamp.0) {
        return Ok(Reply::Return(D3DERR_LIGHTNOTINTHISVIEWPORT));
    }
    view.lights.retain(|at| *at != lamp.0);
    crate::ddraw::d3d::matter::light_mut(ctx.dll_mut(), API, lamp.0)?.viewport = None;
    drop_ref(ctx, lamp.0)?;
    Ok(Reply::Return(DD_OK))
}
