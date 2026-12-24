//! 描く先と深度の面を据えることと、描き始めと描き終わり。
//!
//! 実機 (guest/d3d8init.golden): SetRenderTarget は描く先が NULL なら前のままにし、深度の面が NULL なら外す。成功するといつもビューポートを
//! 描く先の全体にする。描く先より小さい深度の面は拒む。

use crate::guest::Va;
use crate::win::args::ComObject;
use super::image::{USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET, put_words};
use super::object::{pin, unpin};
use super::resource::give;
use super::state::{Key, ONE};
use super::{D3D_OK, D3d8, INVALIDCALL, NOTFOUND};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;

/// 描く先 `target` に、深度の面 `depth` を合わせられるか。
///
/// # 契約
/// - 拒む: 面でないか、標本の数の違う組なら `api` の `End`
/// - 後: 描く先と深度の使い道の面で、深度の面が描く先より小さくなければ真 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Option<u32>) -> Result<(), End>)]
pub(super) fn aim(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, target: u32, depth: Option<u32>) -> Result<(), End> {
    let shape = ctx.dll().image(api, target)?.shape;
    for surface in std::iter::once(target).chain(depth) {
        pin(ctx.dll_mut(), api, surface)?;
    }
    let device = ctx.dll_mut().device_mut(api, this)?;
    let old = (std::mem::replace(&mut device.target, target), std::mem::replace(&mut device.depth, depth));
    device.state.values.insert(Key::Viewport, vec![0, 0, shape.width, shape.height, 0, ONE]);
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// IDirect3DDevice8::GetRenderTarget。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 参照を増やした描く先を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_render_target(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetRenderTarget";
    let target = ctx.dll().device(API, this.0)?.target;
    give(ctx, API, target, out.get())
}

/// IDirect3DDevice8::GetDepthStencilSurface。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 参照を増やした深度の面を書いて D3D_OK。無ければ NULL を書いて D3DERR_NOTFOUND @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_depth_stencil_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetDepthStencilSurface";
    if let Some(depth) = ctx.dll().device(API, this.0)?.depth {
        return give(ctx, API, depth, out.get());
    }
    put_words(ctx, API, out.get(), &[0])?;
    Ok(Reply::Return(NOTFOUND))
}

/// 装置 `this` の描いている間の印を `drawing` にする。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: 印が変わって D3D_OK。もう `drawing` なら INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d8, &str, u32, bool) -> Result<Reply, End>)]
fn turn(d3d: &mut D3d8, api: &'static str, this: u32, drawing: bool) -> Result<Reply, End> {
    let device = d3d.device_mut(api, this)?;
    let before = std::mem::replace(&mut device.drawing, drawing);
    Ok(Reply::Return(if before == drawing { INVALIDCALL } else { D3D_OK }))
}

/// IDirect3DDevice8::BeginScene。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 描き始めて D3D_OK。描いている間なら INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn begin_scene(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::BeginScene";
    turn(ctx.dll_mut(), API, this.0, true)
}

/// IDirect3DDevice8::EndScene。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 描き終えて D3D_OK。描いていなければ INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn end_scene(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::EndScene";
    turn(ctx.dll_mut(), API, this.0, false)
}
