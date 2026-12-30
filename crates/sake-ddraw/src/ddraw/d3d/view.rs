//! IDirect3DViewport・2・3: 描く範囲と、切り取る箱と、背景と、照らす光。

pub(crate) use sake_ddraw_core::scene::Viewport;
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::Reply;

use super::early::{give, root_owner};
use crate::ddraw::Ddraw;
use crate::ddraw::vtables::IDIRECT3DVIEWPORT3;
use crate::ddraw::Kind;

/// ビューポート `this` の状態。
pub(super) fn viewport<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Viewport, End> {
    ddraw.viewport(this).map_err(|halt| ended(api, halt))
}

/// [`viewport`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Viewport, End>)]
pub(super) fn viewport_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Viewport, End> {
    ddraw.viewport_mut(this).map_err(|halt| ended(api, halt))
}

/// IDirect3D2・3::CreateViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateViewport";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    let made = Viewport { owner, device: None, window: None, background: None, lights: Vec::new(), depth: None };
    give(ctx, API, (out, outer), &IDIRECT3DVIEWPORT3, Kind::Viewport(Box::new(made)))
}

