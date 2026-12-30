//! IDirect3DViewport・2・3: 描く範囲と、切り取る箱と、背景と、照らす光。

mod lights;
pub(in crate::ddraw) use lights::{add_light, delete_light};

pub(crate) use sake_ddraw_core::scene::Viewport;
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake_ddraw_core::devices::Edition;

use super::early::{any_early, any_early_mut, give, root_owner};
use super::E_INVALIDARG;
use crate::ddraw::Ddraw;
use crate::ddraw::api::DD_OK;
use crate::ddraw::refs::{core_of, drop_ref, retain};
use crate::ddraw::vtables::IDIRECT3DVIEWPORT3;
use crate::ddraw::Kind;

/// 既にビューポートを照らす光。
const D3DERR_LIGHTHASVIEWPORT: u32 = 0x8876_02EF;
/// ビューポートの光でない。
const D3DERR_LIGHTNOTINTHISVIEWPORT: u32 = 0x8876_02F0;

/// ビューポート `this` の状態。
pub(super) fn viewport<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Viewport, End> {
    ddraw.viewport(this).map_err(|halt| ended(api, halt))
}

/// [`viewport`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Viewport, End>)]
pub(super) fn viewport_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Viewport, End> {
    ddraw.viewport_mut(this).map_err(|halt| ended(api, halt))
}

/// 消える装置の、付いていたビューポート `view` を、どの装置にも付いていない物にする。
#[flux_rs::spec(fn(&mut Ddraw, u32))]
pub(in crate::ddraw) fn detached(ddraw: &mut Ddraw, view: u32) {
    if let Some(crate::ddraw::Object { kind: Kind::Viewport(viewport), .. }) = ddraw.objects.get_mut(&view) {
        viewport.device = None;
    }
}

/// IDirect3D2・3::CreateViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateViewport";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    let made = Viewport { owner, device: None, window: None, background: None, lights: Vec::new(), depth: None };
    give(ctx, API, (out, outer), &IDIRECT3DVIEWPORT3, Kind::Viewport(Box::new(made)))
}

/// IDirect3DDevice2・3::AddViewport。既にどれかの装置に付いていれば E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn add_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::AddViewport";
    let core = core_of(ctx.dll(), this.0);
    any_early(ctx.dll(), API, core)?;
    if viewport(ctx.dll(), API, view.0)?.device.is_some() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    retain(ctx, API, view.0)?;
    viewport_mut(ctx.dll_mut(), API, view.0)?.device = Some(core);
    any_early_mut(ctx.dll_mut(), API, core)?.viewports.push(view.0);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::DeleteViewport。
///
/// 実機: 選んでいるビューポートを外すと選んだものは無くなるが、Direct3D 5 の装置は、選んだときに増やした参照を手放さない
/// (guest/d3d6view.golden の delete)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn delete_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::DeleteViewport";
    let core = core_of(ctx.dll(), this.0);
    let early = any_early_mut(ctx.dll_mut(), API, core)?;
    if !early.viewports.contains(&view.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    early.viewports.retain(|at| *at != view.0);
    let chosen = early.current == Some(view.0);
    if chosen {
        early.current = None;
    }
    let freed = chosen && early.edition == Edition::Third;
    viewport_mut(ctx.dll_mut(), API, view.0)?.device = None;
    if freed {
        drop_ref(ctx, view.0)?;
    }
    drop_ref(ctx, view.0)?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::SetCurrentViewport。この装置に付いていなければ E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_current_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::SetCurrentViewport";
    let core = core_of(ctx.dll(), this.0);
    if !any_early(ctx.dll(), API, core)?.viewports.contains(&view.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    retain(ctx, API, view.0)?;
    if let Some(before) = any_early_mut(ctx.dll_mut(), API, core)?.current.replace(view.0) {
        drop_ref(ctx, before)?;
    }
    Ok(Reply::Return(DD_OK))
}
