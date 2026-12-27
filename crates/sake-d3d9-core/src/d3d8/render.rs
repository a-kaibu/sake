//! 描画の状態とテクスチャの段の状態の方法。
//!
//! 実機 (guest/d3d8state.golden): 256 までのどの番号のどの値も受けて、そのまま返す。読めない番号は据えても D3D_OK で、読むと
//! D3DERR_INVALIDCALL。

use sake_winapi::args::{ComObject, Index, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::fixed::{Deviced, Devices, device};
use super::state::{Fixed, Key, RENDER_STATES, STAGE_COUNT, STAGE_STATES};
use super::words::write_words;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 段 `stage` の状態 `state` の番号。
///
/// # 契約
/// - 拒む: 段が 8、状態が 30 からなら `None`
/// - 後: 状態の番号 @test(tests::stage_states_come_back) @kani(d3d8_state_numbers)
#[must_use]
pub const fn stage_key(stage: Index, state: Number) -> Option<Fixed> {
    if stage.0 < STAGE_COUNT && state.0 < STAGE_STATES { Some(Fixed::Stage(stage.0, state.0)) } else { None }
}

/// IDirect3DDevice8::SetRenderState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、256 からの番号なら止まる
/// - 後: 状態を据えて D3D_OK。読めない番号は何も変えない @test(tests::render_states_come_back)
pub fn set_render_state<K: Deviced>(state: Devices<'_, K>, (this, number, value): (ComObject, Number, Number)) -> Result<Answer, Halt> {
    let device = device(state.objects, this)?;
    if number.0 >= RENDER_STATES {
        return Err(refused(D3d8Case::StateNumber));
    }
    if Key::Render(number.0).initial().is_some() {
        device.state.set_fixed(Fixed::Render(number.0), vec![value.0]);
    }
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetRenderState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、256 からの番号、書けない出力先なら止まる
/// - 後: 値を書いて D3D_OK。読めない番号は何も書かず INVALIDCALL @test(tests::render_states_come_back)
pub fn get_render_state<K: Deviced>(state: Devices<'_, K>, (this, number, out): (ComObject, Number, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    if number.0 >= RENDER_STATES {
        return Err(refused(D3d8Case::StateNumber));
    }
    let Some(words) = device.state.value(Key::Render(number.0)) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetTextureStageState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、段か状態の番号が数を越えれば止まる
/// - 後: 状態を据えて D3D_OK @test(tests::stage_states_come_back)
pub fn set_texture_stage_state<K: Deviced>(state: Devices<'_, K>, (this, stage, number, value): (ComObject, Index, Number, Number)) -> Result<Answer, Halt> {
    let device = device(state.objects, this)?;
    let key = stage_key(stage, number).ok_or_else(|| refused(D3d8Case::StateNumber))?;
    device.state.set_fixed(key, vec![value.0]);
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetTextureStageState。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、段か状態の番号が数を越える、書けない出力先なら止まる
/// - 後: 値を書いて D3D_OK @test(tests::stage_states_come_back)
pub fn get_texture_stage_state<K: Deviced>(state: Devices<'_, K>, (this, stage, number, out): (ComObject, Index, Number, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let key = stage_key(stage, number).ok_or_else(|| refused(D3d8Case::StateNumber))?;
    write_words(&mut guest, out, &[device.state.word(key.into(), 0)])?;
    Ok(Answer::new(D3D_OK))
}
