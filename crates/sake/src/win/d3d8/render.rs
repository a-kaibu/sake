//! 描画の状態とテクスチャの段の状態。
//!
//! 実機 (guest/d3d8state.golden): 256 までのどの番号のどの値も受けて、そのまま返す。読めない番号は据えても D3D_OK で、読むと
//! D3DERR_INVALIDCALL。

use crate::guest::Va;
use crate::win::args::{ComObject, Index, Number};
use super::image::put_words;
use super::state::{Key, RENDER_STATES, STAGE_COUNT, STAGE_STATES, set_value};
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;

/// IDirect3DDevice8::SetRenderState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、256 からの番号なら `End`
/// - 後: 状態を据えて D3D_OK。読めない番号は何も変えない @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を据える途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_render_state(ctx: &mut Ctx<'_, '_, D3d8>, (this, state, value): (ComObject, Number, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetRenderState";
    ctx.dll().device(API, this.0)?;
    if state.0 >= RENDER_STATES {
        return Err(unsupported(API, D3d8Case::StateNumber));
    }
    if Key::Render(state.0).initial().is_some() {
        set_value(ctx, API, this.0, Key::Render(state.0), vec![value.0])?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetRenderState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、256 からの番号、書けない出力先なら `End`
/// - 後: 値を書いて D3D_OK。読めない番号は何も書かず INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_render_state(ctx: &mut Ctx<'_, '_, D3d8>, (this, state, out): (ComObject, Number, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetRenderState";
    let device = ctx.dll().device(API, this.0)?;
    if state.0 >= RENDER_STATES {
        return Err(unsupported(API, D3d8Case::StateNumber));
    }
    let Some(words) = device.state.value(Key::Render(state.0)).map(<[u32]>::to_vec) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// 段 `stage` の状態 `state` の番号。
///
/// # 契約
/// - 拒む: 段が 8、状態が 30 からなら `api` の `End`
/// - 後: 状態の番号 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_state_numbers)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
pub(super) fn stage_key(api: &'static str, stage: u32, state: u32) -> Result<Key, End> {
    if stage < STAGE_COUNT && state < STAGE_STATES { Ok(Key::Stage(stage, state)) } else { Err(unsupported(api, D3d8Case::StateNumber)) }
}

/// IDirect3DDevice8::SetTextureStageState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、段か状態の番号が数を越えれば `End`
/// - 後: 状態を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を据える途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_texture_stage_state(ctx: &mut Ctx<'_, '_, D3d8>, (this, stage, state, value): (ComObject, Index, Number, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetTextureStageState";
    ctx.dll().device(API, this.0)?;
    set_value(ctx, API, this.0, stage_key(API, stage.0, state.0)?, vec![value.0])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetTextureStageState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、段か状態の番号が数を越える、書けない出力先なら `End`
/// - 後: 値を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_texture_stage_state(ctx: &mut Ctx<'_, '_, D3d8>, (this, stage, state, out): (ComObject, Index, Number, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetTextureStageState";
    let device = ctx.dll().device(API, this.0)?;
    let word = device.state.word(stage_key(API, stage.0, state.0)?, 0);
    put_words(ctx, API, out.get(), &[word])?;
    Ok(Reply::Return(D3D_OK))
}
