//! 装置に据えるオブジェクト: 標本のテクスチャ・頂点の流れ・インデックスのバッファ・シェーダーと、流れの割合。
//!
//! 実機 (guest/d3d9state.golden・guest/d3d9param.golden・guest/d3d9bind.golden): 据えても見せる参照は増えず、読むと一つ増える。

use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Index, Number, Offset};
use super::code::Stage;
use super::object::counts::retain;
use super::image::{put_or_raise, put_words};
use super::state::{Key, set_value};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// D3DSTREAMSOURCE_INDEXEDDATA。
const INDEXED_DATA: u32 = 0x4000_0000;
/// D3DSTREAMSOURCE_INSTANCEDATA。
const INSTANCE_DATA: u32 = 0x8000_0000;

/// 装置 `this` の状態 `key` に据えたオブジェクト (無ければ 0) を `out` に書き、その参照を一つ増やす。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `api` の `End`
/// - 後: `out` に据えたオブジェクトの番地 @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, u32) -> Result<(), End>)]
fn lend(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, key: Key, out: u32) -> Result<(), End> {
    let bound = ctx.dll().device(api, this)?.state.bound(key);
    if let Some(object) = bound {
        retain(ctx.dll_mut(), api, object)?;
    }
    put_words(ctx, api, out, &[bound.absent(Absent::Unset, 0)])
}

/// IDirect3DDevice9::SetTexture。
///
/// # 契約
/// - 拒む: 装置でない、無い標本の番号、NULL でもテクスチャでもないものなら `End`
/// - 後: 標本に `texture` が据わる (NULL なら何も)。前に据えていた参照の無いテクスチャは消える @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前のテクスチャを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, texture): (ComObject, Index, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetTexture";
    if texture.0 != 0 {
        ctx.dll().texture(API, texture.0)?;
    }
    let key = Key::Texture(sampler.0);
    if !key.known() {
        return Err(unsupported(API, D3d9Case::StateIndex));
    }
    set_value(ctx, API, this.0, key, texture.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetTexture。
///
/// # 契約
/// - 拒む: 装置でない、無い標本の番号、書けない出力先なら `End`
/// - 後: 据えたテクスチャ (無ければ NULL) を書き、その参照が一つ増える @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetTexture";
    if !Key::Texture(sampler.0).known() {
        return Err(unsupported(API, D3d9Case::StateIndex));
    }
    lend(ctx, API, this.0, Key::Texture(sampler.0), out.get())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetStreamSource。
///
/// # 契約
/// - 拒む: 装置でない、16 番からの流れ、NULL でも頂点バッファでもないもの、ブロックの記録中の 0 でない始まりなら `End`
/// - 後: 流れの元は `buffer` の `offset` バイト目からの `stride` バイトずつ (NULL なら無い)。前に据えていた参照の無い頂点バッファは消える @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9block::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前の頂点バッファを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ComObject, Offset, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_stream_source(ctx: &mut Ctx<'_, '_, D3d9>, (this, stream, buffer, offset, stride): (ComObject, Index, ComObject, Offset, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetStreamSource";
    if buffer.0 != 0 {
        ctx.dll().vertex_buffer(API, buffer.0)?;
    }
    let key = Key::Stream(stream.0);
    if !key.known() {
        return Err(unsupported(API, D3d9Case::StreamIndex));
    }
    // 始まりのある流れをブロックが覚えるかは測っていない。
    if offset.0 != 0 && ctx.dll().device(API, this.0)?.state.recording.is_some() {
        return Err(unsupported(API, D3d9Case::RecordingCall));
    }
    let words = if buffer.0 == 0 { [0; 3] } else { [buffer.0, offset.0, stride.0] };
    set_value(ctx, API, this.0, key, words.as_slice().into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetStreamSource。
///
/// # 契約
/// - 拒む: 装置でない、16 番からの流れ、書けない出力先なら `End`
/// - 後: 流れの元の頂点バッファ (無ければ NULL)・始まり・頂点一つのバイト数 (無ければ 0) を書き、頂点バッファの参照が一つ増える @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_stream_source(ctx: &mut Ctx<'_, '_, D3d9>, (this, stream, out, offset, stride): (ComObject, Index, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetStreamSource";
    let key = Key::Stream(stream.0);
    if !key.known() {
        return Err(unsupported(API, D3d9Case::StreamIndex));
    }
    let [_, start, step] = ctx.dll().device(API, this.0)?.state.words(key).ok_or(sake::win::state("三語でない頂点の流れ"))?;
    lend(ctx, API, this.0, key, out.get())?;
    put_words(ctx, API, offset.get(), &[start])?;
    put_words(ctx, API, stride.get(), &[step])?;
    Ok(Reply::Return(D3D_OK))
}

/// 流れ `stream` の割合 `setting` を実機が受けるか。
///
/// # 契約
/// - 後: 0、インデックスと実体の両方の印、0 番の流れの実体の印は偽。他は真 @test(sake::guests d3d9param::the_default_host_matches_windows) @kani(d3d9_stream_frequencies)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn takes_frequency(stream: u32, setting: u32) -> bool {
    let (indexed, instanced) = (setting & INDEXED_DATA != 0, setting & INSTANCE_DATA != 0);
    setting != 0 && !(instanced && (indexed || stream == 0))
}

/// IDirect3DDevice9::SetStreamSourceFreq。
///
/// # 契約
/// - 拒む: 装置でないか、16 番からの流れなら `End`
/// - 後: [`takes_frequency`] の割合を覚えて D3D_OK、他は何も変えず INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Number)) -> Result<Reply, End>)]
pub(super) fn set_stream_source_freq(ctx: &mut Ctx<'_, '_, D3d9>, (this, stream, setting): (ComObject, Index, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetStreamSourceFreq";
    ctx.dll().device(API, this.0)?;
    let key = Key::Frequency(stream.0);
    if !key.known() {
        return Err(unsupported(API, D3d9Case::StreamIndex));
    }
    if !takes_frequency(stream.0, setting.0) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    set_value(ctx, API, this.0, key, setting.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetStreamSourceFreq。
///
/// # 契約
/// - 拒む: 装置でない、16 番からの流れ、書けない出力先なら `End`
/// - 後: 流れの割合 (設定していなければ 1) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_stream_source_freq(ctx: &mut Ctx<'_, '_, D3d9>, (this, stream, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetStreamSourceFreq";
    if !Key::Frequency(stream.0).known() {
        return Err(unsupported(API, D3d9Case::StreamIndex));
    }
    super::fixed::show(ctx, API, this.0, Key::Frequency(stream.0), out.get())
}

/// IDirect3DDevice9::SetIndices。
///
/// # 契約
/// - 拒む: 装置でないか、NULL でもインデックスのバッファでもないものなら `End`
/// - 後: `buffer` が据わる (NULL なら何も)。前に据えていた参照の無いバッファは消える @test(sake::guests d3d9copy::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前のバッファを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_indices(ctx: &mut Ctx<'_, '_, D3d9>, (this, buffer): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetIndices";
    if buffer.0 != 0 {
        ctx.dll().index_buffer(API, buffer.0)?;
    }
    set_value(ctx, API, this.0, Key::Indices, buffer.0.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetIndices。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 据えたインデックスのバッファ (無ければ NULL) を書き、その参照が一つ増える @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_indices(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    lend(ctx, "IDirect3DDevice9::GetIndices", this.0, Key::Indices, out.get())?;
    Ok(Reply::Return(D3D_OK))
}

/// 種類 `stage` のシェーダーを据える状態。
///
/// # 契約
/// - 後: 頂点なら頂点の、画素なら画素のシェーダーの状態 @test(sake::guests d3d9bind::the_default_host_matches_windows)
const fn shader_key(stage: Stage) -> Key {
    match stage {
        Stage::Vertex => Key::VertexShader,
        Stage::Pixel => Key::PixelShader,
    }
}

/// 装置 `this` に種類 `stage` のシェーダー `shader` を据える。
///
/// # 契約
/// - 拒む: 装置でないか、NULL でもその種類のシェーダーでもないものなら `api` の `End`
/// - 後: `shader` が据わる (NULL なら何も)。前に据えていた参照の無いシェーダーは消える @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前のシェーダーを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Stage, u32, u32) -> Result<Reply, End>)]
fn set_shader(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, stage: Stage, this: u32, shader: u32) -> Result<Reply, End> {
    if shader != 0 && ctx.dll().shader(api, shader)?.stage != stage {
        return Err(unsupported(api, D3d9Case::NotShader));
    }
    set_value(ctx, api, this, shader_key(stage), shader.into())?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` に据えた種類 `stage` のシェーダー (無ければ 0) を `out` に書き、その参照を一つ増やす。
///
/// # 契約
/// - 拒む: 装置でなければ `api` の `End`
/// - 後: `out` に据えたシェーダーの番地。書けない出力先ならアクセス違反の例外で、参照は変わらない @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
/// - 順序: 書いてから参照を増やす
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Stage, u32, u32) -> Result<Reply, End>)]
fn get_shader(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, stage: Stage, this: u32, out: u32) -> Result<Reply, End> {
    let bound = ctx.dll().device(api, this)?.state.bound(shader_key(stage));
    if let Err(raised) = put_or_raise(ctx, out, &[bound.absent(Absent::Unset, 0)])? {
        return Ok(raised);
    }
    if let Some(shader) = bound {
        retain(ctx.dll_mut(), api, shader)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetVertexShader。
///
/// # 契約
/// - 拒む: 装置でないか、NULL でも頂点シェーダーでもないものなら `End`
/// - 後: 頂点シェーダー `shader` が据わる (NULL なら固定の計算に戻る)。見せる参照は変わらない @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前のシェーダーを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_vertex_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    set_shader(ctx, "IDirect3DDevice9::SetVertexShader", Stage::Vertex, this.0, shader.0)
}

/// IDirect3DDevice9::GetVertexShader。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 据えた頂点シェーダー (無ければ NULL) を書き、その参照が一つ増える。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    get_shader(ctx, "IDirect3DDevice9::GetVertexShader", Stage::Vertex, this.0, out.get())
}

/// IDirect3DDevice9::SetPixelShader。
///
/// # 契約
/// - 拒む: 装置でないか、NULL でも画素シェーダーでもないものなら `End`
/// - 後: 画素シェーダー `shader` が据わる (NULL なら固定の計算に戻る)。見せる参照は変わらない @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前のシェーダーを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_pixel_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    set_shader(ctx, "IDirect3DDevice9::SetPixelShader", Stage::Pixel, this.0, shader.0)
}

/// IDirect3DDevice9::GetPixelShader。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 据えた画素シェーダー (無ければ NULL) を書き、その参照が一つ増える。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9bind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で参照の数があふれて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    get_shader(ctx, "IDirect3DDevice9::GetPixelShader", Stage::Pixel, this.0, out.get())
}
