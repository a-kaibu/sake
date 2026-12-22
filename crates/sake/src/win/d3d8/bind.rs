//! 装置に据えるテクスチャ・頂点の流れ・番号のバッファ。
//!
//! 実機 (guest/d3d8state.golden): 据えても見える参照は増えないが、据えた物は参照が無くなっても残る。NULL を据えると物だけが外れ、
//! 頂点の間のバイト数と足す番号は前のまま。

use super::image::put_words;
use super::object::{Kind, retain};
use super::state::{Key, STAGE_COUNT, STREAMS, set_value};
use super::{D3D_OK, D3d8};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;

/// 据える物 `object` が NULL か、条件 `fits` に合う種類か。
///
/// # 契約
/// - 拒む: 合わなければ `api` の `End`
/// - 後: `object` は据えられる @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d8, &str, u32, fn(&Kind) -> bool) -> Result<(), End>)]
fn bindable(d3d: &D3d8, api: &'static str, object: u32, fits: fn(&Kind) -> bool) -> Result<(), End> {
    if object == 0 || fits(&d3d.object(api, object)?.kind) { Ok(()) } else { Err(unsupported(api, D3d8Case::NotDirect3dObject)) }
}

/// 装置 `this` に据えた物 `key` を、参照を増やして `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ `api` の `End`
/// - 後: 番地を書いた。据えていなければ NULL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Key, u32) -> Result<(), End>)]
fn give_bound(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, key: Key, out: u32) -> Result<(), End> {
    let object = ctx.dll().device(api, this)?.state.word(key, 0);
    if object != 0 {
        retain(ctx.dll_mut(), api, object)?;
    }
    put_words(ctx, api, out, &[object])
}

/// 番号 `index` が `count` より小さいことを確かめる。
///
/// # 契約
/// - 拒む: 小さくなければ `api` の `End`
/// - 後: `index` は `count` 未満 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_state_numbers)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&str, u32, u32) -> Result<(), End>)]
pub(super) fn within(api: &'static str, index: u32, count: u32) -> Result<(), End> {
    if index < count { Ok(()) } else { Err(unsupported(api, D3d8Case::StateNumber)) }
}

/// IDirect3DDevice8::SetTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 からの段、テクスチャでない物なら `End`
/// - 後: 段にテクスチャか NULL を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, stage, texture): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetTexture";
    ctx.dll().device(API, this)?;
    within(API, stage, STAGE_COUNT)?;
    bindable(ctx.dll(), API, texture, |kind| matches!(kind, Kind::Texture(_)))?;
    set_value(ctx, API, this, Key::Texture(stage), vec![texture])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 からの段、書けない出力先なら `End`
/// - 後: 参照を増やしたテクスチャか NULL を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, stage, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetTexture";
    ctx.dll().device(API, this)?;
    within(API, stage, STAGE_COUNT)?;
    give_bound(ctx, API, this, Key::Texture(stage), out)?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の `key` に物 `object` と語 `word` を据える。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: 物と語を据えた。NULL なら語は前のまま @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_stream_source(ctx: &mut Ctx<'_, '_, D3d8>, (this, stream, buffer, stride): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetStreamSource";
    ctx.dll().device(API, this)?;
    within(API, stream, STREAMS)?;
    bindable(ctx.dll(), API, buffer, |kind| matches!(kind, Kind::Vertices(_)))?;
    set_pair(ctx, API, this, Key::Stream(stream), buffer, stride)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetStreamSource。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、16 からの流れ、書けない出力先なら `End`
/// - 後: 参照を増やした頂点バッファか NULL と、頂点の間のバイト数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_stream_source(ctx: &mut Ctx<'_, '_, D3d8>, (this, stream, out, stride): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetStreamSource";
    let word = ctx.dll().device(API, this)?.state.word(Key::Stream(stream), 1);
    within(API, stream, STREAMS)?;
    give_bound(ctx, API, this, Key::Stream(stream), out)?;
    put_words(ctx, API, stride, &[word])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetIndices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、番号のバッファでない物なら `End`
/// - 後: 番号のバッファと足す番号を据えて D3D_OK。NULL なら足す番号は前のまま @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_indices(ctx: &mut Ctx<'_, '_, D3d8>, (this, buffer, base): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetIndices";
    ctx.dll().device(API, this)?;
    bindable(ctx.dll(), API, buffer, |kind| matches!(kind, Kind::Indices(_)))?;
    set_pair(ctx, API, this, Key::Indices, buffer, base)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetIndices。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 参照を増やした番号のバッファか NULL と、足す番号を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_indices(ctx: &mut Ctx<'_, '_, D3d8>, (this, out, base): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetIndices";
    let word = ctx.dll().device(API, this)?.state.word(Key::Indices, 1);
    give_bound(ctx, API, this, Key::Indices, out)?;
    put_words(ctx, API, base, &[word])?;
    Ok(Reply::Return(D3D_OK))
}
