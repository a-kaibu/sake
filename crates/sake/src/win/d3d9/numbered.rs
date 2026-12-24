//! 番号で決まる一語の状態: 描画の状態・テクスチャの段の状態・標本の取り方。
//!
//! 実機 (guest/d3d9state.golden): 設定は値を確かめずに覚える。読めない番号への設定も D3D_OK で、読むと D3DERR_INVALIDCALL で何も書かない。

use crate::guest::Va;
use crate::win::args::{ComObject, Index, Number};
use super::image::put_words;
use super::state::{Key, set_value};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// 装置 `this` の状態 `key` に `value` を覚える。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない番号なら `api` の `End`
/// - 後: 状態の値は `value` で、答えは D3D_OK @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, u32) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, key: Key, value: u32) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    if !key.known() {
        return Err(unsupported(api, D3d9Case::StateIndex));
    }
    if key.readable() {
        set_value(ctx, api, this, key, value.into())?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の状態 `key` の値を `out` に書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、深度の面を持つ装置の設定していない D3DRS_ZENABLE、書けない出力先なら `api` の `End`
/// - 後: 読める番号なら値を書いて D3D_OK、読めない番号なら何も書かず INVALIDCALL @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Key, u32) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, key: Key, out: u32) -> Result<Reply, End> {
    let value = ctx.dll().device(api, this)?.state.word(key);
    if key.known() && !key.readable() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let value = value.ok_or(unsupported(api, D3d9Case::StateIndex))?;
    put_words(ctx, api, out, &[value])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetRenderState。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: [`set`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_render_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, state, value): (ComObject, Number, Number)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetRenderState", this.0, Key::Render(state.0), value.0)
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_render_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, state, out): (ComObject, Number, Va)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetRenderState", this.0, Key::Render(state.0), out.get())
}

/// IDirect3DDevice9::SetTextureStageState。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: [`set`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_texture_stage_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, stage, state, value): (ComObject, Index, Number, Number)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetTextureStageState", this.0, Key::Stage(stage.0, state.0), value.0)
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_texture_stage_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, stage, state, out): (ComObject, Index, Number, Va)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetTextureStageState", this.0, Key::Stage(stage.0, state.0), out.get())
}

/// IDirect3DDevice9::SetSamplerState。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: [`set`] @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_sampler_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, state, value): (ComObject, Index, Number, Number)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetSamplerState", this.0, Key::Sampler(sampler.0, state.0), value.0)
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_sampler_state(ctx: &mut Ctx<'_, '_, D3d9>, (this, sampler, state, out): (ComObject, Index, Number, Va)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetSamplerState", this.0, Key::Sampler(sampler.0, state.0), out.get())
}
