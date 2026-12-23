//! IDirect3DSurface9 と、面を作る・写す装置の方法。

use super::bits::{A8R8G8B8, X8R8G8B8};
use super::image::{Image, POOL_DEFAULT, POOL_SYSTEMMEM, Pixels, Shape, Spot, copy_to_memory, lend_dc, lock_image, put_words, return_dc, unlock_image};
use super::object::{Kind, Surface, give_child};
use super::{D3D_OK, D3d9};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// D3DRTYPE_SURFACE。
const TYPE_SURFACE: u32 = 1;

/// IDirect3DSurface9::GetType — D3DRTYPE_SURFACE。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 1 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn surface_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().image("IDirect3DSurface9::GetType", this)?;
    Ok(Reply::Return(TYPE_SURFACE))
}

/// IDirect3DSurface9::GetDesc。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: `out` に D3DSURFACE_DESC @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSurface9::GetDesc";
    let desc = ctx.dll().image(API, this)?.shape.desc();
    put_words(ctx, API, out, &desc)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DSurface9::LockRect。規則は [`lock_image`]。
///
/// # 契約
/// - 拒む: [`lock_image`] が拒めば `End`
/// - 後: [`lock_image`] @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, out, rect, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(lock_image(ctx, "IDirect3DSurface9::LockRect", Spot::Surface(this), out, rect, flags)?))
}

/// IDirect3DSurface9::UnlockRect。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn unlock_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(unlock_image(ctx.dll_mut(), "IDirect3DSurface9::UnlockRect", Spot::Surface(this))?))
}

/// IDirect3DSurface9::GetDC。規則は [`lend_dc`]。
///
/// # 契約
/// - 拒む: [`lend_dc`] が拒めば `End`
/// - 後: [`lend_dc`] @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(lend_dc(ctx, "IDirect3DSurface9::GetDC", this, out)?))
}

/// IDirect3DSurface9::ReleaseDC。規則は [`return_dc`]。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: [`return_dc`] @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn release_surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, (this, hdc): (u32, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(return_dc(ctx, "IDirect3DSurface9::ReleaseDC", this, hdc)?))
}

/// IDirect3DDevice9::CreateOffscreenPlainSurface。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、空の大きさか SYSTEMMEM か DEFAULT の X8R8G8B8 か A8R8G8B8 でない面、書けない出力先、尽きた資源なら `End`
/// - 後: 参照 1 の、画素の全て 0 の新しい面 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9shade::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_offscreen_plain_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, format, pool, out, shared): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateOffscreenPlainSurface";
    ctx.dll().device(API, this)?;
    if shared != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if !matches!(format, X8R8G8B8 | A8R8G8B8) || !matches!(pool, POOL_DEFAULT | POOL_SYSTEMMEM) || width == 0 || height == 0 {
        return Err(unsupported(API, D3d9Case::PlainSurface));
    }
    let shape = Shape { format, usage: 0, pool, width, height };
    let base = ctx.surface_memory(shape.bytes()?)?;
    let image = Image::new(shape, Pixels::Guest(base));
    give_child(ctx, API, this, Kind::Surface(Surface::Own { device: this, image }), out)
}

/// IDirect3DDevice9::GetRenderTargetData。
///
/// # 契約
/// - 拒む: 装置でないか、[`copy_to_memory`] が拒めば `End`
/// - 後: `memory` の画素は `target` の画素 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_render_target_data(ctx: &mut Ctx<'_, '_, D3d9>, (this, target, memory): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetRenderTargetData";
    ctx.dll().device(API, this)?;
    copy_to_memory(ctx, API, target, memory)?;
    Ok(Reply::Return(D3D_OK))
}
