//! IDirect3DSurface8 と IDirect3DVolume8: 作ること、形、Lock。
//!
//! 実機 (guest/d3d8lock.golden): CreateImageSurface は並びの分かる形式をどれも SYSTEMMEM に作る。描く先は標本の数と Lock できることを
//! 一緒に頼めない。Lock できる深度の面は D3DFMT_D16_LOCKABLE だけ。

use sake::win::state;
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, D3dFormat, Flags, Number, ValueType};
use super::adapter::{creatable, samples};
use super::image::{D16_LOCKABLE, Image, Lock, POOL_DEFAULT, POOL_SYSTEMMEM, Place, Shape, Spot, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET, lock_spot, packing, put_words, shown_size, unlock_spot};
use super::object::{Kind, new_object};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Answer;

/// D3DRTYPE_SURFACE。
const SURFACE: u32 = 1;

/// 装置 `this` に面 `image` を足し、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: 尽きた資源か、書けない出力先なら `api` の `End`
/// - 後: 参照 1 の面を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で書けずに止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Image, u32) -> Result<Reply, End>)]
fn give_surface(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, image: Image, out: u32) -> Result<Reply, End> {
    let made = new_object(ctx, 1, Some(this), Kind::Surface(image))?;
    put_words(ctx, api, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// NULL を `out` へ書いて拒む。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<Reply, End>)]
fn refuse(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, out: u32) -> Result<Reply, End> {
    put_words(ctx, api, out, &[0])?;
    Ok(Reply::Return(INVALIDCALL))
}

/// CPU が Lock できる、形 `shape` の面 (中身は 0)。
///
/// # 契約
/// - 拒む: [`Shape::bytes`] の拒むものか、尽きた資源なら `End`
/// - 後: ゲストのメモリに置いた面 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Shape) -> Result<Image, End>)]
pub(super) fn guest_image(ctx: &mut Ctx<'_, '_, D3d8>, shape: Shape) -> Result<Image, End> {
    let base = ctx.surface_memory(shape.bytes().ok_or(state("面のバイト数"))?)?;
    Ok(Image::new(shape, Place::Guest(base)))
}

/// IDirect3DDevice8::CreateImageSurface。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、尽きた資源、書けない出力先なら `End`
/// - 後: SYSTEMMEM の面を書いて D3D_OK。並びの分からない形式、0 の大きさ、塊の境に合わない大きさは NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number, D3dFormat, Va)) -> Result<Reply, End>)]
pub(super) fn create_image_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this, width, height, format, out): (ComObject, Number, Number, D3dFormat, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateImageSurface";
    ctx.dll().device(API, this.0)?;
    let fits = packing(format.0).is_some_and(|packing| width.0.is_multiple_of(packing.side) && height.0.is_multiple_of(packing.side));
    if !fits || width.0 == 0 || height.0 == 0 {
        return refuse(ctx, API, out.get());
    }
    let image = guest_image(ctx, Shape { format: format.0, usage: 0, pool: POOL_SYSTEMMEM, samples: 0, width: width.0, height: height.0, depth: 1 })?;
    give_surface(ctx, API, this.0, image, out.get())
}

/// 使い道が `shape.usage` の面を、標本の数 `shape.samples` で作れるか。
///
/// # 契約
/// - 拒む: 測っていない形式か標本の数なら `api` の `End`
/// - 後: 大きさが 0 でなく、CheckDeviceFormat と CheckDeviceMultiSampleType が受ければ真。描く先の標本の数 2 はどの描ける形式でも受ける @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
fn plain_creatable(api: &'static str, shape: Shape) -> Result<bool, End> {
    let unmeasured = unsupported(api, D3d8Case::SurfaceShape);
    let known = creatable((shape.usage, SURFACE), shape.format).ok_or(unmeasured.clone())?;
    if !known || shape.width == 0 || shape.height == 0 {
        return Ok(false);
    }
    match (shape.usage, shape.samples) {
        (_, 0) | (USAGE_RENDERTARGET, 2) => Ok(true),
        (_, count) => Ok(samples(1, shape.format, true, count).ok_or(unmeasured)? == Answer::Ok),
    }
}

/// IDirect3DDevice8::CreateRenderTarget。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形式か標本の数、尽きた資源、書けない出力先なら `End`
/// - 後: 描く先の面を書いて D3D_OK。作れない形と、標本の数と Lock できることを一緒に頼むのは NULL を書いて、形式 0 は何も書かず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number, D3dFormat, ValueType, Bool32, Va)) -> Result<Reply, End>)]
pub(super) fn create_render_target(ctx: &mut Ctx<'_, '_, D3d8>, (this, width, height, format, count, lockable, out): (ComObject, Number, Number, D3dFormat, ValueType, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateRenderTarget";
    ctx.dll().device(API, this.0)?;
    if format.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shape = Shape { format: format.0, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, samples: count.0, width: width.0, height: height.0, depth: 1 };
    if !plain_creatable(API, shape)? || (count.0 != 0 && lockable.0 != 0) {
        return refuse(ctx, API, out.get());
    }
    let image = if lockable.0 == 0 { Image::hosted(shape)? } else { guest_image(ctx, shape)? };
    give_surface(ctx, API, this.0, image, out.get())
}

/// IDirect3DDevice8::CreateDepthStencilSurface。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形式か標本の数、尽きた資源、書けない出力先なら `End`
/// - 後: 深度の面を書いて D3D_OK。作れない形は NULL を書いて、形式 0 は何も書かず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number, D3dFormat, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this, width, height, format, count, out): (ComObject, Number, Number, D3dFormat, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateDepthStencilSurface";
    ctx.dll().device(API, this.0)?;
    if format.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shape = Shape { format: format.0, usage: USAGE_DEPTHSTENCIL, pool: POOL_DEFAULT, samples: count.0, width: width.0, height: height.0, depth: 1 };
    if !plain_creatable(API, shape)? {
        return refuse(ctx, API, out.get());
    }
    let image = if format.0 == D16_LOCKABLE { guest_image(ctx, shape)? } else { Image::buried(shape)? };
    give_surface(ctx, API, this.0, image, out.get())
}

/// IDirect3DSurface8::GetDesc。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: D3DSURFACE_DESC を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_desc(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSurface8::GetDesc";
    let shape = ctx.dll().image(API, this.0)?.shape;
    let size = shown_size(&ctx.dll().object(API, this.0)?.kind, shape)?;
    put_words(ctx, API, out.get(), &shape.surface_desc(size))?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVolume8::GetDesc。
///
/// # 契約
/// - 拒む: 立体の段でないか、書けない出力先なら `End`
/// - 後: D3DVOLUME_DESC を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume_desc(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVolume8::GetDesc";
    let words = ctx.dll().image(API, this.0)?.shape.volume_desc().ok_or(state("面のバイト数"))?;
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DSurface8::LockRect — 立体の段の LockBox も同じ。
///
/// # 契約
/// - 拒む: 面でない、読めない引数、書けない出力先なら `End`
/// - 後: [`lock_spot`] の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this, out, part, flags): (ComObject, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSurface8::LockRect";
    Ok(Reply::Return(lock_spot(ctx, API, Lock { spot: Spot::Object(this.0), out: out.get(), part: part.get(), flags: flags.0 })?))
}

/// IDirect3DSurface8::UnlockRect — 立体の段の UnlockBox も同じ。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: [`unlock_spot`] の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unlock_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSurface8::UnlockRect";
    Ok(Reply::Return(unlock_spot(ctx.dll_mut(), API, Spot::Object(this.0))?))
}
