//! 描画の状態: 描画の状態の値・テクスチャの段・標本の取り方・据えた資源・場面。
//!
//! 実機 (guest/d3d9state.golden):
//! - 設定は値を確かめずに覚える。最初の値と、読める番号は golden から作った表 (build/d3d9.rs)。読めない番号への設定も D3D_OK で、
//!   読むと D3DERR_INVALIDCALL で何も書かない。
//! - 据えた資源の見せる参照は増えない。参照が 0 になっても据えている間は中身が残り、外したときに消える。
//! - 場面は BeginScene と EndScene の組で、入れ子にも、始めずに終えることもできない (D3DERR_INVALIDCALL)。

use std::collections::BTreeMap;

use super::image::put_words;
use super::object::{retain, settle};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// 画素の標本の数。
const SAMPLERS: usize = 16;

include!(concat!(env!("OUT_DIR"), "/d3d9_state.rs"));

/// 頂点の流れの元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stream {
    /// 頂点バッファのオブジェクト。
    pub(super) buffer: u32,
    /// 始まりのバイト。
    pub(super) offset: u32,
    /// 頂点一つのバイト数。
    pub(super) stride: u32,
}

/// 状態の一つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Field {
    /// 描画の状態 (D3DRENDERSTATETYPE)。
    Render(usize),
    /// テクスチャの段の状態 (段と D3DTEXTURESTAGESTATETYPE)。
    Stage(usize, usize),
    /// 標本の取り方 (標本の番号と D3DSAMPLERSTATETYPE)。
    Sampler(usize, usize),
}

/// 測った番号の欄を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// 実機が D3DERR_INVALIDCALL で断る、使われない番号。
    Refused,
    /// 値。
    Value(u32),
}

impl Field {
    /// 最初の値。
    ///
    /// # 契約
    /// - 拒む: 測っていない番号なら `None`
    /// - 後: 読める番号なら [`Reading::Value`] の最初の値、読めない番号なら [`Reading::Refused`] @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表に無ければ None)
    #[flux_rs::spec(fn(Self) -> Option<Reading>)]
    fn initial(self) -> Option<Reading> {
        let measured = match self {
            Field::Render(state) => RENDER_STATES.get(state)?,
            Field::Stage(stage, state) => TEXTURE_STAGES.get(stage)?.get(state)?,
            Field::Sampler(sampler, state) => {
                if sampler >= SAMPLERS {
                    return None;
                }
                SAMPLER_STATE.get(state)?
            }
        };
        Some(measured.map_or(Reading::Refused, Reading::Value))
    }
}

/// 装置の描画の状態。
#[derive(Debug)]
pub(super) struct State {
    /// 自動の深度の面を持つ装置か (D3DRS_ZENABLE の最初の値が変わる)。
    depth: bool,
    /// 最初の値から設定した欄の値。
    written: BTreeMap<Field, u32>,
    /// 据えたテクスチャ (標本の番号から)。
    textures: BTreeMap<usize, u32>,
    /// 頂点の形。
    pub(super) fvf: u32,
    /// 据えた頂点の流れの 0 番。
    pub(super) stream: Option<Stream>,
    /// 場面の中か。
    pub(super) scene: bool,
    /// 場面の中で描いたことがあるか。
    pub(super) drew: bool,
}

/// D3DRS_ZENABLE。
pub(super) const Z_ENABLE: Field = Field::Render(7);

impl State {
    /// 作ったばかりの装置の状態。
    ///
    /// # 契約
    /// - 後: 何も設定せず、何も据えず、場面の外
    #[flux_rs::spec(fn(bool) -> Self)]
    pub(super) const fn new(depth: bool) -> Self {
        State { depth, written: BTreeMap::new(), textures: BTreeMap::new(), fvf: 0, stream: None, scene: false, drew: false }
    }

    /// 欄 `field` の今の値。
    ///
    /// # 契約
    /// - 拒む: 測っていない番号か、深度の面を持つ装置の設定していない D3DRS_ZENABLE なら `None`
    /// - 後: 読める番号なら、設定した値か最初の値。読めない番号なら [`Reading::Refused`] @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表に無ければ None)
    #[flux_rs::spec(fn(&Self, Field) -> Option<Reading>)]
    fn read(&self, field: Field) -> Option<Reading> {
        let initial = field.initial()?;
        let written = self.written.get(&field).copied();
        if self.depth && field == Z_ENABLE && written.is_none() {
            return None;
        }
        Some(match initial {
            Reading::Refused => Reading::Refused,
            Reading::Value(first) => Reading::Value(written.unwrap_or(first)),
        })
    }

    /// 描く所が読む欄 `field` の値。
    ///
    /// # 契約
    /// - 拒む: 測っていないか読めない番号なら `None`
    /// - 後: 設定した値か最初の値 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表に無ければ None)
    #[flux_rs::spec(fn(&Self, Field) -> Option<u32>)]
    pub(super) fn value(&self, field: Field) -> Option<u32> {
        match self.read(field)? {
            Reading::Refused => None,
            Reading::Value(value) => Some(value),
        }
    }

    /// `sampler` 番に据えたテクスチャ。
    ///
    /// # 契約
    /// - 拒む: 据えていなければ `None`
    /// - 後: 最後に据えたテクスチャ @test(sake::guests d3d9state::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u32>)]
    pub(super) fn texture(&self, sampler: usize) -> Option<u32> {
        self.textures.get(&sampler).copied()
    }

    /// 据えている全ての資源 (同じものが二度現れることがある)。
    ///
    /// # 契約
    /// - 後: 据えたテクスチャと頂点バッファの番地
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn bound(&self) -> Vec<u32> {
        self.textures.values().copied().chain(self.stream.map(|stream| stream.buffer)).collect()
    }
}

/// 番号 `index` を表の添字にする。
///
/// # 契約
/// - 拒む: 添字にできなければ `None`
/// - 後: 同じ値
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32) -> usize)]
fn slot(index: u32) -> usize {
    crate::guest::host_len(index)
}

/// 装置 `this` の欄 `field` に `value` を覚える。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない番号なら `api` の `End`
/// - 後: 欄の値は `value` で、答えは D3D_OK @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Field, u32) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, field: Field, value: u32) -> Result<Reply, End> {
    let device = ctx.dll_mut().device_mut(api, this)?;
    if field.initial().is_none() {
        return Err(unsupported(api, D3d9Case::StateIndex));
    }
    device.state.written.insert(field, value);
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の欄 `field` の値を `out` に書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、書けない出力先なら `api` の `End`
/// - 後: 読める番号なら値を書いて D3D_OK、読めない番号なら何も書かず INVALIDCALL @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Field, u32) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, field: Field, out: u32) -> Result<Reply, End> {
    let read = ctx.dll().device(api, this)?.state.read(field).ok_or(unsupported(api, D3d9Case::StateIndex))?;
    let Reading::Value(value) = read else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, api, out, &[value])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetRenderState。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: [`set`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_render_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, state, value): (u32, u32, u32)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetRenderState", this, Field::Render(slot(state)), value)
}

/// IDirect3DDevice9::GetRenderState。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: [`get`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_render_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, state, out): (u32, u32, u32)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetRenderState", this, Field::Render(slot(state)), out)
}

/// IDirect3DDevice9::SetTextureStageState。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: [`set`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_texture_stage_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, stage, state, value): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetTextureStageState", this, Field::Stage(slot(stage), slot(state)), value)
}

/// IDirect3DDevice9::GetTextureStageState。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: [`get`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_texture_stage_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, stage, state, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetTextureStageState", this, Field::Stage(slot(stage), slot(state)), out)
}

/// IDirect3DDevice9::SetSamplerState。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: [`set`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_sampler_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, state, value): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetSamplerState", this, Field::Sampler(slot(sampler), slot(state)), value)
}

/// IDirect3DDevice9::GetSamplerState。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: [`get`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_sampler_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, state, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetSamplerState", this, Field::Sampler(slot(sampler), slot(state)), out)
}

/// IDirect3DDevice9::SetTexture。テクスチャの見せる参照は変わらない。
///
/// # 契約
/// - 拒む: 装置でない、無い標本の番号、NULL でもテクスチャでもないものなら `End`
/// - 後: 標本に `texture` が据わる (NULL なら何も)。前に据えていた参照の無いテクスチャは消える @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前のテクスチャを消す途中で止まる
/// - 順序: 据え替えてから前のテクスチャを消す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, texture): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetTexture";
    let sampler = slot(sampler);
    if texture != 0 {
        ctx.dll().texture(API, texture)?;
    }
    let state = &mut ctx.dll_mut().device_mut(API, this)?.state;
    if sampler >= SAMPLERS {
        return Err(unsupported(API, D3d9Case::StateIndex));
    }
    let before = if texture == 0 { state.textures.remove(&sampler) } else { state.textures.insert(sampler, texture) };
    if let Some(before) = before {
        settle(ctx, API, before)?;
    }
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetTexture";
    let sampler = slot(sampler);
    let bound = ctx.dll().device(API, this)?.state.texture(sampler);
    if sampler >= SAMPLERS {
        return Err(unsupported(API, D3d9Case::StateIndex));
    }
    if let Some(texture) = bound {
        retain(ctx.dll_mut(), API, texture)?;
    }
    put_words(ctx, API, out, &[bound.unwrap_or(0)])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetFVF。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 頂点の形は `fvf` @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_fvf(ctx: &mut Ctx<'_, '_, D3d9>, (this, fvf): (u32, u32)) -> Result<Reply, End> {
    ctx.dll_mut().device_mut("IDirect3DDevice9::SetFVF", this)?.state.fvf = fvf;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetFVF。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: `out` に頂点の形 (設定していなければ 0) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_fvf(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetFVF";
    let fvf = ctx.dll().device(API, this)?.state.fvf;
    put_words(ctx, API, out, &[fvf])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetStreamSource。頂点バッファの見せる参照は変わらない。
///
/// # 契約
/// - 拒む: 装置でない、0 番でない流れ、NULL でも頂点バッファでもないものなら `End`
/// - 後: 流れの元は `buffer` の `offset` バイト目からの `stride` バイトずつ (NULL なら無い)。前に据えていた参照の無い頂点バッファは消える @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前の頂点バッファを消す途中で止まる
/// - 順序: 据え替えてから前の頂点バッファを消す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_stream_source(ctx: &mut Ctx<'_, '_, D3d9>, (this, stream, buffer, offset, stride): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetStreamSource";
    if buffer != 0 {
        ctx.dll().vertex_buffer(API, buffer)?;
    }
    let state = &mut ctx.dll_mut().device_mut(API, this)?.state;
    if stream != 0 {
        return Err(unsupported(API, D3d9Case::StreamIndex));
    }
    let next = if buffer == 0 { None } else { Some(Stream { buffer, offset, stride }) };
    if let Some(before) = std::mem::replace(&mut state.stream, next) {
        settle(ctx, API, before.buffer)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetStreamSource。
///
/// # 契約
/// - 拒む: 装置でない、0 番でない流れ、書けない出力先なら `End`
/// - 後: 流れの元の頂点バッファ (無ければ NULL)・始まり・頂点一つのバイト数 (無ければ 0) を書き、頂点バッファの参照が一つ増える @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_stream_source(ctx: &mut Ctx<'_, '_, D3d9>, (this, stream, out, offset, stride): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetStreamSource";
    let source = ctx.dll().device(API, this)?.state.stream;
    if stream != 0 {
        return Err(unsupported(API, D3d9Case::StreamIndex));
    }
    if let Some(source) = source {
        retain(ctx.dll_mut(), API, source.buffer)?;
    }
    let source = source.unwrap_or(Stream { buffer: 0, offset: 0, stride: 0 });
    put_words(ctx, API, out, &[source.buffer])?;
    put_words(ctx, API, offset, &[source.offset])?;
    put_words(ctx, API, stride, &[source.stride])?;
    Ok(Reply::Return(D3D_OK))
}

/// 場面の中かを `inside` へ変える。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 既に `inside` なら変わらず INVALIDCALL、他は `inside` で D3D_OK @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, bool) -> Result<Reply, End>)]
fn turn_scene(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, inside: bool) -> Result<Reply, End> {
    let state = &mut ctx.dll_mut().device_mut(api, this)?.state;
    let before = std::mem::replace(&mut state.scene, inside);
    Ok(Reply::Return(if before == inside { INVALIDCALL } else { D3D_OK }))
}

/// IDirect3DDevice9::BeginScene。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 場面の中。既に中なら INVALIDCALL @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn begin_scene(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    turn_scene(ctx, "IDirect3DDevice9::BeginScene", this, true)
}

/// IDirect3DDevice9::EndScene。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 場面の外。既に外なら INVALIDCALL @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn end_scene(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    turn_scene(ctx, "IDirect3DDevice9::EndScene", this, false)
}
