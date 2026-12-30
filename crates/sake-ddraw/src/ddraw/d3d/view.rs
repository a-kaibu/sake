//! IDirect3DViewport・2・3: 描く範囲と、切り取る箱と、背景と、照らす光。

pub(crate) use sake_ddraw_core::scene::Viewport;
use sake::end::End;
use sake::win::kernel32::vm::ended;

use crate::ddraw::Ddraw;

/// ビューポート `this` の状態。
pub(super) fn viewport<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Viewport, End> {
    ddraw.viewport(this).map_err(|halt| ended(api, halt))
}

/// [`viewport`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Viewport, End>)]
pub(super) fn viewport_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Viewport, End> {
    ddraw.viewport_mut(this).map_err(|halt| ended(api, halt))
}

