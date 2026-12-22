//! IDirect3DVertexBuffer9: 作ること、形、Lock。
//!
//! 実機 (guest/d3d9init.golden): 長さ 0 は D3DERR_INVALIDCALL で NULL を書く。Lock はいつも先頭から `offset` バイト先の番地を書き、
//! 長さ 0 (終わりまで) も終わりを越える範囲も D3D_OK。Unlock は Lock していなくても D3D_OK。

use super::image::{POOL_DEFAULT, POOL_MANAGED, put_words};
use super::object::{Kind, VertexBuffer, new_child};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::ddraw::d3d::fvf_stride;
use crate::win::state;

/// D3DUSAGE_WRITEONLY。
const USAGE_WRITEONLY: u32 = 8;
/// D3DRTYPE_VERTEXBUFFER。
const TYPE_VERTEXBUFFER: u32 = 6;
/// D3DFMT_VERTEXDATA。
const VERTEXDATA: u32 = 100;

/// IDirect3DDevice9::CreateVertexBuffer。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か置き場所、頂点一つより短い長さ、書けない出力先、尽きた資源なら `End`
/// - 後: 長さ 0 なら INVALIDCALL と NULL、他は参照 1 の、中身の全て 0 の新しい頂点バッファ @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_vertex_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, length, usage, fvf, pool, out, shared): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateVertexBuffer";
    ctx.dll().device(API, this)?;
    if shared != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if length == 0 {
        put_words(ctx, API, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    if !matches!(usage, 0 | USAGE_WRITEONLY) || !matches!(pool, POOL_DEFAULT | POOL_MANAGED) {
        return Err(unsupported(API, D3d9Case::BufferUsage));
    }
    if length < fvf_stride(fvf) {
        return Err(unsupported(API, D3d9Case::VertexSize));
    }
    let base = super::needs::allocate_resource(ctx, length)?;
    let buffer = VertexBuffer { device: this, length, usage, fvf, pool, base };
    let made = new_child(ctx, API, this, &super::vtables::IDIRECT3DVERTEXBUFFER9, Kind::VertexBuffer(buffer))?;
    put_words(ctx, API, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer9::GetType — D3DRTYPE_VERTEXBUFFER。
///
/// # 契約
/// - 拒む: 頂点バッファでなければ `End`
/// - 後: 6 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn buffer_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().vertex_buffer("IDirect3DVertexBuffer9::GetType", this)?;
    Ok(Reply::Return(TYPE_VERTEXBUFFER))
}

/// IDirect3DVertexBuffer9::GetDesc。
///
/// # 契約
/// - 拒む: 頂点バッファでないか、書けない出力先なら `End`
/// - 後: `out` に D3DVERTEXBUFFER_DESC (D3DFMT_VERTEXDATA、種類、使い道、置き場所、長さ、FVF) @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn buffer_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer9::GetDesc";
    let buffer = ctx.dll().vertex_buffer(API, this)?;
    let desc = [VERTEXDATA, TYPE_VERTEXBUFFER, buffer.usage, buffer.pool, buffer.length, buffer.fvf];
    put_words(ctx, API, out, &desc)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer9::Lock。
///
/// # 契約
/// - 拒む: 頂点バッファでない、測っていない旗、32 ビットに収まらない番地、書けない出力先なら `End`
/// - 後: `out` に先頭から `offset` バイト先の番地 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, offset, _size, out, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer9::Lock";
    let base = ctx.dll().vertex_buffer(API, this)?.base;
    if flags != 0 {
        return Err(unsupported(API, D3d9Case::LockFlags));
    }
    let bits = base.get().checked_add(offset).ok_or(state("頂点バッファの番地"))?;
    put_words(ctx, API, out, &[bits])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer9::Unlock。
///
/// # 契約
/// - 拒む: 頂点バッファでなければ `End`
/// - 後: D3D_OK @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn unlock_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().vertex_buffer("IDirect3DVertexBuffer9::Unlock", this)?;
    Ok(Reply::Return(D3D_OK))
}
