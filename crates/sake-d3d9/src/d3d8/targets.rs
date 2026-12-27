//! 描く先と深度の面を据えることと、描き始めと描き終わり。
//!
//! 実機 (guest/d3d8init.golden): SetRenderTarget は描く先が NULL なら前のままにし、深度の面が NULL なら外す。成功するといつもビューポートを
//! 描く先の全体にする。描く先より小さい深度の面は拒む。

use sake_raster::geom::Size;
use sake::win::args::ComObject;
use super::image::{USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET};
use super::object::{pin, unpin};
use super::state::{Key, full_view};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;

/// 描く先 `target` に、深度の面 `depth` を合わせられるか。
///
/// # 契約
/// - 拒む: 面でないか、標本の数の違う組なら `api` の `End`
/// - 後: 描く先と深度の使い道の面で、深度の面が描く先より小さくなければ真 @test(sake::guests d3d8init::the_default_host_matches_windows)
fn matched(d3d: &D3d8, api: &'static str, target: u32, depth: Option<u32>) -> Result<bool, End> {
    let target = d3d.image(api, target)?.shape;
    let Some(depth) = depth else {
        return Ok(target.usage == USAGE_RENDERTARGET);
    };
    let depth = d3d.image(api, depth)?.shape;
    let used = (target.usage, depth.usage) == (USAGE_RENDERTARGET, USAGE_DEPTHSTENCIL);
    if used && target.samples != depth.samples {
        return Err(unsupported(api, D3d8Case::SurfaceShape));
    }
    Ok(used && depth.width >= target.width && depth.height >= target.height)
}

/// 装置 `this` に描く先と深度の面を据え、ビューポートを描く先の全体にする。
///
/// # 契約
/// - 拒む: 装置か面でないか、消せなければ `api` の `End`
/// - 後: 新しい面を留めて前の面の留めを外した @test(sake::guests d3d8init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Option<u32>) -> Result<(), End>)]
pub(super) fn aim(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, target: u32, depth: Option<u32>) -> Result<(), End> {
    let shape = ctx.dll().image(api, target)?.shape;
    for surface in std::iter::once(target).chain(depth) {
        pin(ctx.dll_mut(), api, surface)?;
    }
    let device = ctx.dll_mut().device_mut(api, this)?;
    let old = (std::mem::replace(&mut device.target, target), std::mem::replace(&mut device.depth, depth));
    device.state.values.insert(Key::Viewport, full_view(Size { width: shape.width, height: shape.height }));
    for surface in std::iter::once(old.0).chain(old.1) {
        unpin(ctx, api, surface)?;
    }
    Ok(())
}

/// IDirect3DDevice8::SetRenderTarget。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 か面でない、標本の数の違う組なら `End`
/// - 後: 描く先 (NULL なら前のまま) と深度の面 (NULL なら外す) を据え、ビューポートを描く先の全体にして D3D_OK。使い道の違う面と小さい深度の面は何も変えず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_render_target(ctx: &mut Ctx<'_, '_, D3d8>, (this, target, depth): (ComObject, ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetRenderTarget";
    let device = ctx.dll().device(API, this.0)?;
    let target = if target.0 == 0 { device.target } else { target.0 };
    let depth = (depth.0 != 0).then_some(depth.0);
    if !matched(ctx.dll(), API, target, depth)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    aim(ctx, API, this.0, target, depth)?;
    Ok(Reply::Return(D3D_OK))
}
