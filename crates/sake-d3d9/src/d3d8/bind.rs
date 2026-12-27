//! 装置に据えるテクスチャ・頂点の流れ・番号のバッファ。
//!
//! 実機 (guest/d3d8state.golden): 据えても見える参照は増えないが、据えた物は参照が無くなっても残る。NULL を据えると物だけが外れ、
//! 頂点の間のバイト数と足す番号は前のまま。

use sake::win::args::{ComObject, DataLength, Index};
use super::object::Kind;
use super::state::{Key, STAGE_COUNT, STREAMS, set_value};
use super::{D3D_OK, D3d8};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;

/// 据える物 `object` が NULL か、条件 `fits` に合う種類か。
///
/// # 契約
/// - 拒む: 合わなければ `api` の `End`
/// - 後: `object` は据えられる @test(sake::guests d3d8state::the_default_host_matches_windows)
fn bindable(d3d: &D3d8, api: &'static str, object: u32, fits: fn(&Kind) -> bool) -> Result<(), End> {
    if object == 0 || fits(&d3d.object(api, object)?.kind) { Ok(()) } else { Err(unsupported(api, D3d8Case::NotDirect3dObject)) }
}

/// 番号 `index` が `count` より小さいことを確かめる。
///
/// # 契約
/// - 拒む: 小さくなければ `api` の `End`
/// - 後: `index` は `count` 未満 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_state_numbers)
pub(super) fn within(api: &'static str, index: u32, count: u32) -> Result<(), End> {
    if index < count { Ok(()) } else { Err(unsupported(api, D3d8Case::StateNumber)) }
}

/// IDirect3DDevice8::SetTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 からの段、テクスチャでない物なら `End`
/// - 後: 段にテクスチャか NULL を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, stage, texture): (ComObject, Index, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetTexture";
    ctx.dll().device(API, this.0)?;
    within(API, stage.0, STAGE_COUNT)?;
    bindable(ctx.dll(), API, texture.0, |kind| matches!(kind, Kind::Texture(_)))?;
    set_value(ctx, API, this.0, Key::Texture(stage.0), vec![texture.0])?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の `key` に物 `object` と語 `word` を据える。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: 物と語を据えた。NULL なら語は前のまま @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Key, u32, u32) -> Result<(), End>)]
fn set_pair(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, key: Key, object: u32, word: u32) -> Result<(), End> {
    let word = if object == 0 { ctx.dll().device(api, this)?.state.word(key, 1) } else { word };
    set_value(ctx, api, this, key, vec![object, word])
}

/// IDirect3DDevice8::SetStreamSource。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、16 からの流れ、頂点バッファでない物なら `End`
/// - 後: 流れに頂点バッファと頂点の間のバイト数を据えて D3D_OK。NULL ならバイト数は前のまま @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ComObject, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_stream_source(ctx: &mut Ctx<'_, '_, D3d8>, (this, stream, buffer, stride): (ComObject, Index, ComObject, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetStreamSource";
    ctx.dll().device(API, this.0)?;
    within(API, stream.0, STREAMS)?;
    bindable(ctx.dll(), API, buffer.0, |kind| matches!(kind, Kind::Vertices(_)))?;
    set_pair(ctx, API, this.0, Key::Stream(stream.0), buffer.0, stride.0)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetIndices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、番号のバッファでない物なら `End`
/// - 後: 番号のバッファと足す番号を据えて D3D_OK。NULL なら足す番号は前のまま @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn set_indices(ctx: &mut Ctx<'_, '_, D3d8>, (this, buffer, base): (ComObject, ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetIndices";
    ctx.dll().device(API, this.0)?;
    bindable(ctx.dll(), API, buffer.0, |kind| matches!(kind, Kind::Indices(_)))?;
    set_pair(ctx, API, this.0, Key::Indices, buffer.0, base.0)?;
    Ok(Reply::Return(D3D_OK))
}
