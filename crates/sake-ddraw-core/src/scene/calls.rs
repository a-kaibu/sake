//! IDirect3DMaterial と IDirect3DLight の記述の読み書き。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::objects::{Kind, Table};
use crate::scene::{Light, Material};
use crate::sizes;
use crate::view::{LIGHT_WORDS, LIGHT2_WORDS, light_accepted};

/// D3DMATERIAL の大きさ。
const MATERIAL_SIZE: u32 = 80;

impl Table {
    /// 材料 `this` の状態。
    ///
    /// # Errors
    ///
    /// 材料でなければ扱わない使い方。
    pub fn material(&self, this: u32) -> Result<&Material, Halt> {
        let Kind::Material(material) = self.kind(this)? else { return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())) };
        Ok(material)
    }

    /// 光 `this` の状態。
    ///
    /// # Errors
    ///
    /// 光でなければ扱わない使い方。
    pub fn light_mut(&mut self, this: u32) -> Result<&mut Light, Halt> {
        let Kind::Light(light) = self.kind_mut(this)? else { return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())) };
        Ok(light)
    }
}

/// IDirect3DMaterial3::SetMaterial。大きさが違えば E_INVALIDARG。
///
/// # Errors
///
/// 材料でないか、読めない入力なら扱わない使い方。
pub fn set_d3d_material(mut state: Surfaces<'_>, (this, given): (ComObject, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    state.table.material(core)?;
    if state.word(given)? != MATERIAL_SIZE {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let words = state.words(given)?;
    if let Kind::Material(material) = state.table.kind_mut(core)? {
        material.words = words;
    }
    Ok(Answer::new(DD_OK))
}

/// IDirect3DMaterial3::GetMaterial。大きさが違えば E_INVALIDARG。
///
/// # Errors
///
/// 材料でないか、触れられない番地なら扱わない使い方。
pub fn get_d3d_material(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = state.table.material(state.table.core_of(this.0))?.words;
    if state.word(out)? != MATERIAL_SIZE {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.put_words(out, &words)?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DMaterial3::GetHandle。番号は材料の番地で、参照は増えない。
///
/// # Errors
///
/// 材料か版の古い装置でないか、書けない出力先なら扱わない使い方。
pub fn get_material_handle(mut state: Surfaces<'_>, (this, device, out): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    state.table.material(core)?;
    let device = state.table.core_of(device.0);
    if state.table.any_device7(device)?.early.is_none() {
        return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()));
    }
    state.put_words(out, &[core])?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DLight::SetLight。大きさと種類が受け付けるものでなければ E_INVALIDARG。
///
/// # Errors
///
/// 光でないか、読めない入力なら扱わない使い方。
pub fn set_d3d_light(mut state: Surfaces<'_>, (this, given): (ComObject, Va)) -> Result<Answer, Halt> {
    state.table.light_mut(this.0)?;
    let size = state.word(given)?;
    if !sizes::light_of(size, sizes::LightWords { first: LIGHT_WORDS, second: LIGHT2_WORDS }) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let bytes = state.read(given, sake_num::host_len(size))?;
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    if !light_accepted(&words) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.table.light_mut(this.0)?.words = words;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DLight::GetLight。決めた記述を、決めたときの大きさのまま書く。決めていなければ何も書かず DD_OK。
///
/// # Errors
///
/// 光でないか、触れられない番地なら扱わない使い方。
pub fn get_d3d_light(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = state.table.light_mut(this.0)?.words.clone();
    if !sizes::light_of(state.word(out)?, sizes::LightWords { first: LIGHT_WORDS, second: LIGHT2_WORDS }) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.put_words(out, &words)?;
    Ok(Answer::new(DD_OK))
}
