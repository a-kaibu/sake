//! IDirect3DVertexBuffer9 と IDirect3DIndexBuffer9: 作ること、形、Lock。
//!
//! 実機 (guest/d3d9init.golden・guest/d3d9own.golden): 長さ 0 は D3DERR_INVALIDCALL で NULL を書く。Lock はいつも先頭から `offset` バイト先の番地を書き、
//! 長さ 0 (終わりまで) も終わりを越える範囲も D3D_OK。Unlock は Lock していなくても D3D_OK。

use crate::guest::Va;
use crate::win::args::{ComObject, D3dFormat, D3dPool, DataLength, Flags, Offset};
use super::image::{POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM, put_words};
use super::object::{Buffer, ComKind, Kind, give_child};
use super::texture::USAGE_DYNAMIC;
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
/// D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY。
const DYNAMIC_WRITEONLY: u32 = USAGE_DYNAMIC | USAGE_WRITEONLY;
/// D3DRTYPE_VERTEXBUFFER。
const TYPE_VERTEXBUFFER: u32 = 6;
/// D3DRTYPE_INDEXBUFFER。
const TYPE_INDEXBUFFER: u32 = 7;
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, DataLength, Flags, Flags, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_vertex_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, length, usage, fvf, pool, out, shared): (ComObject, DataLength, Flags, Flags, D3dPool, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateVertexBuffer";
    ctx.dll().device(API, this.0)?;
    if shared.get() != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if length.0 == 0 {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    if !matches!(usage.0, 0 | USAGE_WRITEONLY) || !matches!(pool.0, POOL_DEFAULT | POOL_MANAGED) {
        return Err(unsupported(API, D3d9Case::BufferUsage));
    }
    if length.0 < fvf_stride(fvf.0) {
        return Err(unsupported(API, D3d9Case::VertexSize));
    }
    let base = ctx.surface_memory(length.0)?;
    let buffer = Buffer { device: this.0, length: length.0, usage: usage.0, form: fvf.0, pool: pool.0, base };
    give_child(ctx, API, this.0, Kind::VertexBuffer(buffer), out.get())
}

/// インデックス一つの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Width {
    /// D3DFMT_INDEX16。
    Short,
    /// D3DFMT_INDEX32。
    Long,
}

impl Width {
    /// D3DFORMAT の語 `format` の幅。
    ///
    /// # 契約
    /// - 拒む: インデックスの形式でなければ `None`
    /// - 後: INDEX16 (101) か INDEX32 (102) の幅 @test(sake::guests d3d9copy::the_default_host_matches_windows) @kani(d3d9_index_widths)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    pub(super) const fn from_format(format: u32) -> Option<Self> {
        match format {
            101 => Some(Width::Short),
            102 => Some(Width::Long),
            _ => None,
        }
    }

    /// インデックス一つのバイト数。
    ///
    /// # 契約
    /// - 後: 2 か 4 @kani(d3d9_index_widths)
    #[flux_rs::spec(fn(Self) -> u32{v: v == 2 || v == 4})]
    pub(super) const fn bytes(self) -> u32 {
        match self {
            Width::Short => 2,
            Width::Long => 4,
        }
    }
}

/// IDirect3DDevice9::CreateIndexBuffer。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か置き場所なら `End`
/// - 後: 長さ 0・インデックスでない形式・MANAGED の動的なバッファは `out` に NULL を書いて INVALIDCALL、他は `length` バイトのインデックスのバッファを書いて D3D_OK @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中身の領域を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_index_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, length, usage, format, pool, out, shared): (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateIndexBuffer";
    ctx.dll().device(API, this.0)?;
    if shared.get() != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if length.0 == 0 || Width::from_format(format.0).is_none() || (usage.0, pool.0) == (USAGE_DYNAMIC, POOL_MANAGED) {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    if !matches!((usage.0, pool.0), (0, POOL_DEFAULT | POOL_MANAGED | POOL_SYSTEMMEM) | (USAGE_WRITEONLY | DYNAMIC_WRITEONLY, POOL_DEFAULT)) {
        return Err(unsupported(API, D3d9Case::BufferUsage));
    }
    let base = ctx.surface_memory(length.0)?;
    give_child(ctx, API, this.0, Kind::IndexBuffer(Buffer { device: this.0, length: length.0, usage: usage.0, form: format.0, pool: pool.0, base }), out.get())
}

/// IDirect3DVertexBuffer9::GetType と IDirect3DIndexBuffer9::GetType — D3DRTYPE_VERTEXBUFFER か D3DRTYPE_INDEXBUFFER。
///
/// # 契約
/// - 拒む: 頂点かインデックスのバッファでなければ `End`
/// - 後: 頂点バッファなら 6、インデックスのバッファなら 7 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn buffer_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (kind, _) = ctx.dll().buffer("IDirect3DResource9::GetType", this.0)?;
    Ok(Reply::Return(if kind == ComKind::IndexBuffer { TYPE_INDEXBUFFER } else { TYPE_VERTEXBUFFER }))
}

/// IDirect3DIndexBuffer9::GetDesc。
///
/// # 契約
/// - 拒む: インデックスのバッファでないか、書けない出力先なら `End`
/// - 後: 形式、D3DRTYPE_INDEXBUFFER、使い道、置き場所、長さを書いて D3D_OK @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `out` に書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn index_buffer_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DIndexBuffer9::GetDesc";
    let buffer = ctx.dll().index_buffer(API, this.0)?;
    let desc = [buffer.form, TYPE_INDEXBUFFER, buffer.usage, buffer.pool, buffer.length];
    put_words(ctx, API, out.get(), &desc)?;
    Ok(Reply::Return(D3D_OK))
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn buffer_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer9::GetDesc";
    let buffer = ctx.dll().vertex_buffer(API, this.0)?;
    let desc = [VERTEXDATA, TYPE_VERTEXBUFFER, buffer.usage, buffer.pool, buffer.length, buffer.form];
    put_words(ctx, API, out.get(), &desc)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer9::Lock と IDirect3DIndexBuffer9::Lock。
///
/// # 契約
/// - 拒む: 頂点バッファでない、測っていない旗、32 ビットに収まらない番地、書けない出力先なら `End`
/// - 後: `out` に先頭から `offset` バイト先の番地 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Offset, DataLength, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, offset, _size, out, flags): (ComObject, Offset, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer9::Lock";
    let base = ctx.dll().buffer(API, this.0)?.1.base;
    if flags.0 != 0 {
        return Err(unsupported(API, D3d9Case::LockFlags));
    }
    let bits = base.get().checked_add(offset.0).ok_or(state("Lock したバッファの番地"))?;
    put_words(ctx, API, out.get(), &[bits])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer9::Unlock と IDirect3DIndexBuffer9::Unlock。
///
/// # 契約
/// - 拒む: 頂点バッファでなければ `End`
/// - 後: D3D_OK @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unlock_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().buffer("IDirect3DVertexBuffer9::Unlock", this.0)?;
    Ok(Reply::Return(D3D_OK))
}
