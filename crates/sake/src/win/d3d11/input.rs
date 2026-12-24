//! 頂点と番号のバッファ・頂点のつなぎ方・流し出す先を文脈に渡し、尋ねる方法。
//!
//! 実機 (guest/d3d11slots.golden): 歩幅・ずれ・形・つなぎ方はどの値も持つ。同じバッファを流し出す先と頂点か番号の口の両方には
//! 結び付けず、流し出す先が勝つ。先に流し出す先なら頂点と番号の口は空になって語だけを持ち、後からなら語も 0 に戻る。

use crate::guest::Va;
use crate::win::args::{ComObject, DataLength, DxgiFormat, Index, Offset, ValueType};
use super::bind::{Slot, attach, hand, pointers, spread, within};
use super::constants::buffer;
use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::{Id, put};

/// 頂点のバッファの口の数 (D3D11_IA_VERTEX_INPUT_RESOURCE_SLOT_COUNT)。
const VERTICES: u32 = 32;
/// 流し出す先の口の数 (D3D11_SO_BUFFER_SLOT_COUNT)。
const STREAMS: u32 = 4;
/// 頂点のバッファにする旗 (D3D11_BIND_VERTEX_BUFFER)。
const VERTEX: u32 = 1;
/// 番号のバッファにする旗 (D3D11_BIND_INDEX_BUFFER)。
const INDEX: u32 = 2;
/// 流し出す先にする旗 (D3D11_BIND_STREAM_OUTPUT)。
const STREAM: u32 = 0x10;

/// 読む口に結び付ける、ポインタ `this` のバッファ。
///
/// # 契約
/// - 拒む: NULL でも旗 `bind` を持つバッファでもなければ `End`
/// - 後: バッファの番号。流し出す先に結び付けたバッファなら空 @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn readable(dxgi: &Dxgi, api: &'static str, context: Id, this: u32, bind: u32) -> Result<Option<Id>, End> {
    let Some(id) = buffer(dxgi, api, this, bind)? else {
        return Ok(None);
    };
    let streamed = !dxgi.pipeline(context)?.holding(id, |slot| matches!(slot, Slot::Stream(_))).is_empty();
    Ok(if streamed { None } else { Some(id) })
}

/// ID3D11DeviceContext::IASetVertexBuffers。
///
/// # 契約
/// - 拒む: 文脈と頂点のバッファでない、32 個の口の外、読めない番地なら `End`
/// - 後: 口がそのバッファ (NULL と、流し出す先のバッファなら空) と、歩幅とずれ @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ia_set_vertex_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, strides, offsets): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IASetVertexBuffers";
    let context = ctx.dll().context(API, this.0)?;
    within(API, VERTICES, (start.0, count.0))?;
    let list = pointers(ctx, API, list.get(), count.0)?;
    let strides = pointers(ctx, API, strides.get(), count.0)?;
    let offsets = pointers(ctx, API, offsets.get(), count.0)?;
    for ((slot, this), (stride, offset)) in (start.0..VERTICES).zip(list).zip(strides.into_iter().zip(offsets)) {
        let new = readable(ctx.dll(), API, context, this, VERTEX)?;
        ctx.dll_mut().pipeline_mut(context)?.vertices.insert(slot, [stride, offset]);
        attach(ctx, context, Slot::Vertex(slot), new)?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IAGetVertexBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、32 個の口の外、書けない出力先なら `End`
/// - 後: NULL でない出力先に、口のバッファ (参照を一つずつ増やす) か NULL・歩幅・ずれを書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_vertex_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, out, strides, offsets): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IAGetVertexBuffers";
    let context = ctx.dll().context(API, this.0)?;
    within(API, VERTICES, (start.0, count.0))?;
    if out.get() != 0 {
        spread(ctx, API, context, (out.get(), count.0), |at| Slot::Vertex(start.0.saturating_add(at)))?;
    }
    let known = &ctx.dll().pipeline(context)?.vertices;
    let mut lists = [Vec::new(), Vec::new()];
    for (slot, _) in (start.0..VERTICES).zip(0..count.0) {
        let words = known.get(&slot).copied().unwrap_or([0; 2]);
        for (list, word) in lists.iter_mut().zip(words) {
            list.extend(word.to_le_bytes());
        }
    }
    for (out, list) in [strides, offsets].into_iter().zip(lists) {
        if out.get() != 0 {
            put(ctx, API, out.get(), &list)?;
        }
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IASetIndexBuffer。
///
/// # 契約
/// - 拒む: 文脈と番号のバッファでなければ `End`
/// - 後: 番号の口がそのバッファ (NULL と、流し出す先のバッファなら空) と、形とずれ @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, DxgiFormat, Offset)) -> Result<Reply, End>)]
pub(super) fn ia_set_index_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, format, offset): (ComObject, ComObject, DxgiFormat, Offset)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IASetIndexBuffer";
    let context = ctx.dll().context(API, this.0)?;
    let new = readable(ctx.dll(), API, context, index.0, INDEX)?;
    ctx.dll_mut().pipeline_mut(context)?.index = [format.0, offset.0];
    attach(ctx, context, Slot::Index, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IAGetIndexBuffer。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: NULL でない出力先に、番号のバッファ (参照を一つ増やす) か NULL・形・ずれを書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_index_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, format, offset): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IAGetIndexBuffer";
    let context = ctx.dll().context(API, this.0)?;
    hand(ctx, API, context, Slot::Index, out.get())?;
    let known = ctx.dll().pipeline(context)?.index;
    for (out, word) in [format, offset].into_iter().zip(known) {
        if out.get() != 0 {
            put(ctx, API, out.get(), &word.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IASetPrimitiveTopology。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 頂点のつなぎ方が渡した語 (どの値でも) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文脈の状態を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType)) -> Result<Reply, End>)]
pub(super) fn ia_set_primitive_topology(ctx: &mut Ctx<'_, '_, Dxgi>, (this, topology): (ComObject, ValueType)) -> Result<Reply, End> {
    let context = ctx.dll().context("ID3D11DeviceContext::IASetPrimitiveTopology", this.0)?;
    ctx.dll_mut().pipeline_mut(context)?.topology = topology.0;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IAGetPrimitiveTopology。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 頂点のつなぎ方を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_primitive_topology(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IAGetPrimitiveTopology";
    let context = ctx.dll().context(API, this.0)?;
    let known = ctx.dll().pipeline(context)?.topology;
    put(ctx, API, out.get(), &known.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::SOSetTargets。
///
/// # 契約
/// - 拒む: 文脈と流し出す先のバッファでない、四つの口の外、読めない番地なら `End`
/// - 後: 四つの口がその順のバッファで、残りは空。同じバッファの頂点と番号の口は空になり、語も 0 に戻る。同じバッファを二つの口へ渡せば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn so_set_targets(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, offsets): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SOSetTargets";
    let context = ctx.dll().context(API, this.0)?;
    within(API, STREAMS, (0, count.0))?;
    let mut new = Vec::new();
    for this in pointers(ctx, API, list.get(), count.0)? {
        let id = buffer(ctx.dll(), API, this, STREAM)?;
        if id.is_some() && new.contains(&id) {
            return Ok(Reply::Return(0));
        }
        new.push(id);
    }
    if offsets.get() != 0 {
        pointers(ctx, API, offsets.get(), count.0)?;
    }
    for id in new.iter().flatten() {
        for slot in ctx.dll().pipeline(context)?.holding(*id, |slot| matches!(slot, Slot::Vertex(_) | Slot::Index)) {
            let pipeline = ctx.dll_mut().pipeline_mut(context)?;
            if let Slot::Vertex(at) = slot {
                pipeline.vertices.remove(&at);
            } else {
                pipeline.index = [0; 2];
            }
            attach(ctx, context, slot, None)?;
        }
    }
    for (slot, id) in (0..STREAMS).zip(new.into_iter().chain(core::iter::repeat(None))) {
        attach(ctx, context, Slot::Stream(slot), id)?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::SOGetTargets。
///
/// # 契約
/// - 拒む: 文脈でない、四つの口の外、書けない出力先なら `End`
/// - 後: 口のバッファ (参照を一つずつ増やす) か NULL を並べて書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn so_get_targets(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, out): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SOGetTargets";
    let context = ctx.dll().context(API, this.0)?;
    within(API, STREAMS, (0, count.0))?;
    spread(ctx, API, context, (out.get(), count.0), Slot::Stream)?;
    Ok(Reply::Return(0))
}
