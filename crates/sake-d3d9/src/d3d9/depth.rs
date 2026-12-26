//! 深度の面: CreateDepthStencilSurface・SetDepthStencilSurface・GetDepthStencilSurface と、装置と共に作る自動の深度の面。

use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, D3dFormat, Number, ValueType};
use sake_d3d9_core::d3d9::bits::DepthFormat;
use super::object::counts::{give, pin, unpin};
use super::image::{Image, POOL_DEFAULT, Pixels, Shape, put_words};
use super::object::{Class, Kind, Surface, give_child, new_object};
use sake_d3d9_core::d3d9::present::{AutoDepth, Present};
use super::texture::LARGEST;
use super::{D3D_OK, D3d9, INVALIDCALL, NOTFOUND};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// D3DUSAGE_DEPTHSTENCIL。
const USAGE_DEPTHSTENCIL: u32 = 2;
/// 測った最も長い一辺。テクスチャの限りより長い一辺も作れる。
const LONGEST: u32 = LARGEST + 1;

/// 形式 `format`、標本の数と質 `samples` の深度の面の中身。
///
/// # 契約
/// - 後: 深度の使い道で DEFAULT に置く面。Lock できる形式なら Lock できる @test(sake::guests d3d9chain::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (覚えるだけ)
const fn depth_image(format: DepthFormat, width: u32, height: u32, samples: [u32; 2]) -> Image {
    let mut image = Image::new(Shape { format: format.word(), usage: USAGE_DEPTHSTENCIL, pool: POOL_DEFAULT, width, height, depth: 1 }, Pixels::Depth(samples));
    image.lockable = format.lockable();
    image
}

/// 設定 `settled` の求める自動の深度の面を、見せる参照 0 で作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 求めていれば、裏の面の大きさの、装置 `device` の持つ新しい面の番地 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Present) -> Result<Option<u32>, End>)]
pub(super) fn automatic_depth(ctx: &mut Ctx<'_, '_, D3d9>, device: u32, settled: Present) -> Result<Option<u32>, End> {
    match settled.depth {
        AutoDepth::Made(format) => new_object(ctx, 0, Kind::Surface(Surface::Back { device, chain: None, image: depth_image(format, settled.width, settled.height, [0, 0]) })).map(Some),
        AutoDepth::Absent { .. } => Ok(None),
    }
}

/// IDirect3DDevice9::CreateDepthStencilSurface。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない標本の組か大きさ、書けない出力先、尽きた資源なら `End`
/// - 後: 参照 1 の新しい深度の面で D3D_OK。装置の参照が一つ増える。深度の面にならない形式か 0 の一辺は NULL を書いて INVALIDCALL @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_depth_stencil_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, format, samples, quality, _discard, out, shared): (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateDepthStencilSurface";
    ctx.dll().device(API, this.0)?;
    if shared.get() != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if !matches!((samples.0, quality.0), (0, 0 | 1) | (1 | 2, 0)) || width.0 > LONGEST || height.0 > LONGEST {
        return Err(unsupported(API, D3d9Case::DepthShape));
    }
    let Some(format) = DepthFormat::from_word(format.0).filter(|_| width.0 != 0 && height.0 != 0) else {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    give_child(ctx, API, this.0, Kind::Surface(Surface::Own { device: this.0, image: depth_image(format, width.0, height.0, [samples.0, quality.0]) }), out.get())
}

/// IDirect3DDevice9::SetDepthStencilSurface。
///
/// # 契約
/// - 拒む: 装置でないか、Direct3D 9 の面でないオブジェクトなら `End`
/// - 後: 深度の面なら据えて D3D_OK で、見せる参照は変わらない。NULL なら外して D3D_OK、深度の面でない面なら据えた面を変えず INVALIDCALL @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据えた後で前の面を消せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_depth_stencil_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, surface): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetDepthStencilSurface";
    ctx.dll().device(API, this.0)?;
    let next = if surface.0 == 0 { None } else { Some(surface.0) };
    if let Some(surface) = next {
        if ctx.dll().class(API, surface)? != Class::Depth {
            return Ok(Reply::Return(INVALIDCALL));
        }
        pin(ctx.dll_mut(), API, surface)?;
    }
    if let Some(before) = std::mem::replace(&mut ctx.dll_mut().device_mut(API, this.0)?.depth, next) {
        unpin(ctx, API, before)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetDepthStencilSurface。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 深度の面が在れば書いてその参照が一つ増え、無ければ NULL を書いて NOTFOUND @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_depth_stencil_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDepthStencilSurface";
    if let Some(depth) = ctx.dll().device(API, this.0)?.depth {
        return give(ctx, API, depth, out.get());
    }
    put_words(ctx, API, out.get(), &[0])?;
    Ok(Reply::Return(NOTFOUND))
}
