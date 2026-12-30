//! 番号で決まる一語の状態: 描画の状態・テクスチャの段の状態・標本の取り方。
//!
//! 実機 (guest/d3d9state.golden): 設定は値を確かめずに覚える。読めない番号への設定も D3D_OK で、読むと D3DERR_INVALIDCALL で何も書かない。

use sake_winapi::args::{ComObject, Index, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::set_value;
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, device, refused, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::state::Key;

/// 装置 `this` の状態 `key` に `value` を覚える。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない番号なら止まる
/// - 後: 読める番号なら値は `value`。答えは D3D_OK @test(super::tests::a_numbered_state_reads_back)
fn set(state: Calling<'_>, this: u32, key: Key, value: u32) -> Result<(u32, Cleanup<Va>), Halt> {
    device(state.objects, this)?;
    if !key.known() {
        return Err(refused(D3d9Case::StateIndex));
    }
    let cleanup = if key.readable() { set_value(state.objects, this, key, value.into())? } else { Cleanup::default() };
    Ok((D3D_OK, cleanup))
}

/// 装置 `this` の状態 `key` の値を `out` に書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、深度の面を持つ装置の設定していない D3DRS_ZENABLE、書けない出力先なら止まる
/// - 後: 読める番号なら値を書いて D3D_OK、読めない番号なら何も書かず INVALIDCALL @test(super::tests::a_numbered_state_reads_back)
fn get(state: Calling<'_>, this: u32, key: Key, out: Va) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let value = device(objects, this)?.state.word(key);
    if key.known() && !key.readable() {
        return Ok(Answer::new(INVALIDCALL));
    }
    let value = value.ok_or_else(|| refused(D3d9Case::StateIndex))?;
    write_words(&mut guest, out, &[value])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::SetRenderState の、答えと返すもの。
pub struct SetRenderState;

impl Reclaiming for SetRenderState {
    type Args = (ComObject, Number, Number);
    type State<'a> = Calling<'a>;

    fn run(state: Calling<'_>, (this, number, value): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        set(state, this.0, Key::Render(number.0), value.0)
    }
}

/// IDirect3DDevice9::SetTextureStageState の、答えと返すもの。
pub struct SetTextureStageState;

impl Reclaiming for SetTextureStageState {
    type Args = (ComObject, Index, Number, Number);
    type State<'a> = Calling<'a>;

    fn run(state: Calling<'_>, (this, stage, number, value): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        set(state, this.0, Key::Stage(stage.0, number.0), value.0)
    }
}

/// IDirect3DDevice9::SetSamplerState の、答えと返すもの。
pub struct SetSamplerState;

impl Reclaiming for SetSamplerState {
    type Args = (ComObject, Index, Number, Number);
    type State<'a> = Calling<'a>;

    fn run(state: Calling<'_>, (this, sampler, number, value): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        set(state, this.0, Key::Sampler(sampler.0, number.0), value.0)
    }
}

/// IDirect3DDevice9::GetRenderState。
///
/// # 契約
/// - 拒む: [`get`] が拒めば止まる
/// - 後: [`get`] @test(super::tests::a_numbered_state_reads_back)
pub fn get_render_state(state: Calling<'_>, (this, number, out): (ComObject, Number, Va)) -> Result<Answer, Halt> {
    get(state, this.0, Key::Render(number.0), out)
}

/// IDirect3DDevice9::GetTextureStageState。
///
/// # 契約
/// - 拒む: [`get`] が拒めば止まる
/// - 後: [`get`] @test(super::tests::a_numbered_state_reads_back)
pub fn get_texture_stage_state(state: Calling<'_>, (this, stage, number, out): (ComObject, Index, Number, Va)) -> Result<Answer, Halt> {
    get(state, this.0, Key::Stage(stage.0, number.0), out)
}

/// IDirect3DDevice9::GetSamplerState。
///
/// # 契約
/// - 拒む: [`get`] が拒めば止まる
/// - 後: [`get`] @test(super::tests::a_numbered_state_reads_back)
pub fn get_sampler_state(state: Calling<'_>, (this, sampler, number, out): (ComObject, Index, Number, Va)) -> Result<Answer, Halt> {
    get(state, this.0, Key::Sampler(sampler.0, number.0), out)
}
