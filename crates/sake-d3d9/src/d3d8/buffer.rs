//! IDirect3DVertexBuffer8・IDirect3DIndexBuffer8: 作ること、形、Lock。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): Lock は範囲も旗も重ねた Lock も確かめず、いつも先頭から `offset` バイト先の番地を書く。
//! Unlock はいつも D3D_OK。

use sake_d3d9_core::d3d8::address::Past;
use sake_save::Save;
use sake::win::args::{ComObject, D3dFormat, D3dPool, DataLength, Flags, Offset};
use super::image::{POOL_MANAGED, POOL_SYSTEMMEM, put_words};
use super::object::{Kind, new_object};
use sake_d3d9_core::d3d8::texture::USAGE_DYNAMIC;
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_raster::fixed3d::fvf_stride;

/// D3DFMT_VERTEXDATA。
const VERTEXDATA: u32 = 100;
/// D3DFMT_INDEX16。
const INDEX16: u32 = 101;
/// D3DFMT_INDEX32。
const INDEX32: u32 = 102;
/// バッファの受ける使い道 (D3DUSAGE_WRITEONLY から D3DUSAGE_DYNAMIC まで)。
const USAGES: u32 = 0x3F8;

/// 頂点か番号のバッファの状態。
#[derive(Debug, Save)]
pub(super) struct Buffer {
    /// 使い道 (D3DUSAGE_*)。
    #[save(1)]
    pub(super) usage: u32,
    /// 置き場所 (D3DPOOL)。
    #[save(2)]
    pub(super) pool: u32,
    /// バイト数。
    #[save(3)]
    pub(super) length: u32,
    /// 頂点の形 (D3DFVF_*) か、番号の形式 (D3DFORMAT)。
    #[save(4)]
    pub(super) form: u32,
    /// 中身の先頭。
    #[save(5)]
    pub(super) base: Va,
}

/// 使い道 `usage` と置き場所 `pool` のバッファを作れるか。
///
/// # 契約
/// - 後: 知られた使い道で、置き場所が SYSTEMMEM までで、動的なら MANAGED でなければ真 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_buffer_usages)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn placeable(usage: u32, pool: u32) -> bool {
    usage & !USAGES == 0 && pool <= POOL_SYSTEMMEM && !(pool == POOL_MANAGED && usage & USAGE_DYNAMIC != 0)
}

/// 装置 `this` に `length` バイトのバッファを作り、番地を `out` へ書く。`least` は受ける最も小さいバイト数 (無い形式なら `None`)。
///
/// # 契約
/// - 拒む: 装置でない、尽きた資源、書けない出力先なら `api` の `End`
/// - 後: 参照 1 のバッファ (中身は 0) を書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファを作った後で書けずに止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Buffer, Option<u32>, fn(Buffer) -> Kind, u32) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, asked: Buffer, least: Option<u32>, kind: fn(Buffer) -> Kind, out: u32) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    let long = least.is_some_and(|least| asked.length >= least.max(1));
    if !long || !placeable(asked.usage, asked.pool) {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let base = ctx.surface_memory(asked.length)?;
    let made = new_object(ctx, 1, Some(this), kind(Buffer { base, ..asked }))?;
    put_words(ctx, api, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::CreateVertexBuffer。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、尽きた資源、書けない出力先なら `End`
/// - 後: 頂点バッファを書いて D3D_OK。0 か頂点の形の一つに足りない長さと、作れない使い道と置き場所は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, DataLength, Flags, Flags, D3dPool, Va)) -> Result<Reply, End>)]
pub(super) fn create_vertex_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this, length, usage, fvf, pool, out): (ComObject, DataLength, Flags, Flags, D3dPool, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateVertexBuffer";
    let asked = Buffer { usage: usage.0, pool: pool.0, length: length.0, form: fvf.0, base: Va::new(0) };
    create(ctx, API, this.0, asked, Some(fvf_stride(fvf.0)), Kind::Vertices, out.get())
}

/// IDirect3DDevice8::CreateIndexBuffer。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、尽きた資源、書けない出力先なら `End`
/// - 後: 番号のバッファを書いて D3D_OK。番号の形式でないか、一つに足りない長さと、作れない使い道と置き場所は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End>)]
pub(super) fn create_index_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this, length, usage, format, pool, out): (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateIndexBuffer";
    let least = match format.0 {
        INDEX16 => Some(2),
        INDEX32 => Some(4),
        _ => None,
    };
    let asked = Buffer { usage: usage.0, pool: pool.0, length: length.0, form: format.0, base: Va::new(0) };
    create(ctx, API, this.0, asked, least, Kind::Indices, out.get())
}

/// IDirect3DVertexBuffer8::Lock — 番号のバッファも同じ。
///
/// # 契約
/// - 拒む: バッファでないか、書けない出力先なら `End`
/// - 後: 先頭から `offset` バイト先の番地を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Offset, DataLength, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this, offset, _size, out, _flags): (ComObject, Offset, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer8::Lock";
    let base = ctx.dll().buffer(API, this.0)?.base;
    put_words(ctx, API, out.get(), &[Past { base: base.get(), skip: offset.0 }.wrapped()])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer8::Unlock — 番号のバッファも同じ。
///
/// # 契約
/// - 拒む: バッファでなければ `End`
/// - 後: D3D_OK (Lock していなくても) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unlock_buffer(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer8::Unlock";
    ctx.dll().buffer(API, this.0)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DVertexBuffer8::GetDesc。
///
/// # 契約
/// - 拒む: バッファでないか、書けない出力先なら `End`
/// - 後: D3DVERTEXBUFFER_DESC (形式 D3DFMT_VERTEXDATA、種類 6、使い道、置き場所、バイト数、頂点の形) を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn vertex_buffer_desc(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer8::GetDesc";
    let buffer = ctx.dll().buffer(API, this.0)?;
    let desc = [VERTEXDATA, 6, buffer.usage, buffer.pool, buffer.length, buffer.form];
    put_words(ctx, API, out.get(), &desc)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DIndexBuffer8::GetDesc。
///
/// # 契約
/// - 拒む: バッファでないか、書けない出力先なら `End`
/// - 後: D3DINDEXBUFFER_DESC (形式、種類 7、使い道、置き場所、バイト数) を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn index_buffer_desc(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DIndexBuffer8::GetDesc";
    let buffer = ctx.dll().buffer(API, this.0)?;
    let desc = [buffer.form, 7, buffer.usage, buffer.pool, buffer.length];
    put_words(ctx, API, out.get(), &desc)?;
    Ok(Reply::Return(D3D_OK))
}
