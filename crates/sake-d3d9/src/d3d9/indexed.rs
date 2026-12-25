//! インデックスで頂点を選ぶ描画: DrawIndexedPrimitive・DrawIndexedPrimitiveUP。
//!
//! 実機 (guest/d3d9copy.golden): 最小の番号と頂点の数の引数は使われない。DrawIndexedPrimitiveUP は描いた後、頂点の流れの 0 番と
//! インデックスのバッファを外す。

use sake::win::args::{ComObject, D3dFormat, DataLength, Index, ValueType};
use super::draw::{admitted, draw, first_stream, primitive, unbind_stream};
use super::state::{Key, set_value};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_d3d9_core::d3d9::draw::Primitive;
use sake_d3d9_core::common::indices;
use sake_raster::shading::indices::Width;
use sake_d3d9_core::d3d9::indices::Chosen;

/// E_FAIL。
const FAIL: u32 = 0x8000_4005;

/// インデックスのバイト列の在りか。
#[derive(Clone, Copy, Debug)]
struct Indices {
    /// 始まりの番地。
    from: Va,
    /// 一つの幅。
    width: Width,
    /// 足す番号。
    base: i32,
}

/// 頂点の在りか。
#[derive(Clone, Copy, Debug)]
struct Vertices {
    /// 0 番の頂点の番地。
    from: Va,
    /// 頂点一つのバイト数 (0 でない)。
    stride: u32,
    /// 読んでよいバイト数 (バッファの終わりまで)。ゲストの番地から直に読むなら `None`。
    room: Option<u32>,
}

/// インデックス `indices` の選ぶ頂点 `vertices` で、`kind` の図形を `count` 個描く。
///
/// # 契約
/// - 拒む: バッファの外の頂点、読めないインデックスか頂点、[`draw`] の拒む描き方なら `api` の `End`
/// - 後: 選んだ頂点を番号で分け持って [`draw`] した @test(sake::guests d3d9copy::the_default_host_matches_windows) @test(sake::guests d3d9turn::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
///
/// 篩型で絞らない: 番地と個数はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, (Primitive, u32), Indices, Vertices) -> Result<(), End>)]
fn draw_chosen(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, (kind, count): (Primitive, u32), indices: Indices, vertices: Vertices) -> Result<(), End> {
    let outside = || unsupported(api, D3d9Case::DrawVertex);
    let unreadable = D3d9Case::UnreadableArgs;
    let length = kind.vertices(count).and_then(|corners| corners.checked_mul(indices.width.bytes())).ok_or_else(outside)?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), indices.from, host_len(length)).or_unsupported(api, unreadable)?;
    if bytes.is_empty() {
        return Ok(());
    }
    let chosen = Chosen::new(&bytes, indices.width, indices.base).ok_or_else(outside)?;
    // 使う番号の範囲を一度に読み、使う頂点を一つずつ取り出す。
    let (skip, end) = chosen.span(vertices.stride).ok_or_else(outside)?;
    if vertices.room.is_some_and(|room| end > room) {
        return Err(outside());
    }
    let from = Va::new(vertices.from.get().checked_add(skip).ok_or_else(outside)?);
    let pool = abi::read_vec(ctx.process(), ctx.env(), from, host_len(end.saturating_sub(skip))).or_unsupported(api, unreadable)?;
    let shared = chosen.shared(&pool, vertices.stride).ok_or(state("読んだ範囲の頂点"))?;
    draw(ctx, api, this, kind, &shared.vertices, host_len(vertices.stride), Some(&shared.order))
}

/// IDirect3DDevice9::DrawIndexedPrimitive。
///
/// # 契約
/// - 拒む: 装置でない、点か線の図形、流れの無い、バッファの外のインデックスか頂点、[`draw`] の拒む描き方なら `End`
/// - 後: インデックスのバッファが無いか [`admitted`] でなければ INVALIDCALL、個数 0 と使われない図形は何も描かず D3D_OK、他は `start` 番からのインデックスに `base` を足した番号の頂点で描いた D3D_OK @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いたことを覚えた後で止まる。読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index, Index, DataLength, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_primitive(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, base, _least, _count, start, count): (ComObject, ValueType, Index, Index, DataLength, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::DrawIndexedPrimitive";
    let [vertices, offset, stride] = first_stream(ctx.dll(), API, this.0)?;
    let Some(bound) = ctx.dll().device(API, this.0)?.state.bound(Key::Indices) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !admitted(ctx.dll_mut(), API, this.0)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if count.0 == 0 {
        return Ok(Reply::Return(D3D_OK));
    }
    let Some(kind) = primitive(API, kind.0)? else {
        return Ok(Reply::Return(D3D_OK));
    };
    let outside = || unsupported(API, D3d9Case::DrawVertex);
    let indices = ctx.dll().index_buffer(API, bound)?;
    let width = indices::width(indices.form).ok_or(state("インデックスのバッファの形式"))?;
    let skip = start.0.checked_mul(width.bytes()).ok_or_else(outside)?;
    let end = kind.vertices(count.0).and_then(|corners| corners.checked_mul(width.bytes())).and_then(|length| length.checked_add(skip));
    if end.is_none_or(|end| end > indices.length) {
        return Err(outside());
    }
    let indices = Indices { from: Va::new(indices.base.get().checked_add(skip).ok_or(state("インデックスの番地"))?), width, base: base.0.cast_signed() };
    if vertices == 0 {
        return Err(outside());
    }
    let buffer = ctx.dll().vertex_buffer(API, vertices)?;
    let room = buffer.length.checked_sub(offset).ok_or_else(outside)?;
    let from = Va::new(buffer.base.get().checked_add(offset).ok_or(state("頂点の番地"))?);
    draw_chosen(ctx, API, this.0, (kind, count.0), indices, Vertices { from, stride, room: Some(room) })?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::DrawIndexedPrimitiveUP — ゲストのメモリのインデックスと頂点で描く。
///
/// # 契約
/// - 拒む: 装置でない、点か線の図形、読めないインデックスか頂点、[`draw`] の拒む描き方なら `End`
/// - 後: 頂点一つが 0 バイトなら INVALIDCALL、次にインデックスでない形式なら E_FAIL で、どちらも何も変わらない。他は頂点の流れの 0 番とインデックスのバッファが無くなり、[`admitted`] でなければ何も描かず INVALIDCALL、描ければインデックスの選ぶ頂点で描いた (個数 0 と使われない図形は何も描かない) D3D_OK @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた後で、前のバッファを消す途中で止まる
/// - 順序: 描いてからバッファを外す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_primitive_up(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, _least, _vertices, count, indices, format, vertices, stride): (ComObject, ValueType, Index, DataLength, DataLength, Va, D3dFormat, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::DrawIndexedPrimitiveUP";
    ctx.dll().device(API, this.0)?;
    if stride.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let Some(width) = indices::width(format.0) else {
        return Ok(Reply::Return(FAIL));
    };
    let admitted = admitted(ctx.dll_mut(), API, this.0)?;
    if admitted && count.0 != 0 && let Some(kind) = primitive(API, kind.0)? {
        draw_chosen(ctx, API, this.0, (kind, count.0), Indices { from: indices, width, base: 0 }, Vertices { from: vertices, stride: stride.0, room: None })?;
    }
    unbind_stream(ctx, API, this.0)?;
    set_value(ctx, API, this.0, Key::Indices, 0.into())?;
    Ok(Reply::Return(if admitted { D3D_OK } else { INVALIDCALL }))
}
