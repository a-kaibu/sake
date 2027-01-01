//! IDirect3DDevice 2 と 3 の状態の問い合わせと、光の状態。

use sake_num::{Clamped, host_len};
use sake_winapi::args::{ComObject, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::caps::{hardware, record, software};
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG, E_NOTIMPL};
use super::broken;
use crate::devices::Edition;
use crate::held::Early;
use crate::legacy::{LATER, has_light_state, is_followed};
use crate::objects::{Kind, Table};
use crate::texels::Put;
use crate::tracking::STATS_BYTES;

impl Table {
    /// インターフェイス `this` の装置の、Direct3D 6 までの状態。
    pub(crate) fn early_of(&self, this: u32) -> Result<&Early, Halt> {
        self.any_device7(self.core_of(this))?.early.as_ref().ok_or(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()))
    }

    /// [`Table::early_of`] の書き換える形。
    pub(crate) fn early_of_mut(&mut self, this: u32) -> Result<&mut Early, Halt> {
        let core = self.core_of(this);
        self.any_device7_mut(core)?.early.as_mut().ok_or(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()))
    }
}

/// IDirect3DDevice2・3::GetRenderState。0 は E_INVALIDARG、256 からは止まる。
///
/// # Errors
///
/// 版の古い装置でないか、256 以上の状態か、書けない出力先なら扱わない使い方。
pub fn get_render_state_early(mut state: Surfaces<'_>, (this, index, out): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let device = state.table.any_device7(core)?;
    let index = usize::clamped(index.0);
    if index == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    // 装置の 136 からの状態は描くために光の状態から組むもので、ゲストの置いた値ではない。
    let later = &state.table.early_of(core)?.later;
    let given = match index.checked_sub(LATER) {
        Some(at) => later.get(at),
        None => device.states.get(index),
    };
    let value = *given.ok_or(Halt::Refused(DdrawCase::OtherEarlyState.into()))?;
    state.put_words(out, &[value])?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::GetStats。版 2 は D3DSTATS の大きさを書いた出力先に数を書き、他は E_INVALIDARG。版 3 は E_NOTIMPL
/// (実機: d3d6count.golden)。
///
/// # Errors
///
/// 版の古い装置でないか、触れられない番地なら扱わない使い方。
pub fn get_stats_early(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let early = state.table.early_of(this.0)?;
    if early.edition == Edition::Third {
        return Ok(Answer::new(E_NOTIMPL));
    }
    let counts = early.counts;
    if out.get() == 0 || state.word(out)? != STATS_BYTES {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.put_words(out, &counts.words())?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::GetLightState。無い番号は E_INVALIDARG。
///
/// # Errors
///
/// 版の古い装置でないか、書けない出力先なら扱わない使い方。
pub fn get_light_state(mut state: Surfaces<'_>, (this, index, out): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    let early = state.table.early_of(this.0)?;
    let index = usize::clamped(index.0);
    let Some(value) = early.light_states.get(index).copied().filter(|_| has_light_state(early.edition, index)) else { return Ok(Answer::new(E_INVALIDARG)) };
    state.put_words(out, &[value])?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::SetLightState。Direct3D 5 の COLORVERTEX は何もせず DD_OK。材料 (1) は 0 か材料の番号。
///
/// # Errors
///
/// 版の古い装置でないか、無い番号か、材料でない値なら扱わない使い方。
pub fn set_light_state(state: Surfaces<'_>, (this, index, value): (ComObject, ValueType, Number)) -> Result<Answer, Halt> {
    const MATERIAL: usize = 1;
    let core = state.table.core_of(this.0);
    let edition = state.table.early_of(core)?.edition;
    let index = usize::clamped(index.0);
    let known = value.0 == 0 || matches!(state.table.kind(value.0), Ok(Kind::Material(_)));
    if !(1..=8).contains(&index) || (index == MATERIAL && !known) {
        return Err(Halt::Refused(DdrawCase::OtherEarlyState.into()));
    }
    if has_light_state(edition, index)
        && let Some(slot) = state.table.early_mut(core)?.light_states.get_mut(index)
    {
        *slot = value.0;
    }
    Ok(Answer::new(DD_OK))
}

/// IDirect3DTexture2::GetHandle。面を指す 0 でない番号を書く。参照は増えない (d3d6text.golden)。
///
/// # Errors
///
/// 面か版の古い装置でないか、書けない出力先なら扱わない使い方。
pub fn get_texture_handle(mut state: Surfaces<'_>, (this, device, out): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    state.table.surface(core)?;
    state.table.early_of(device.0)?;
    let handle = state.table.handles.handle_of(core);
    state.put_words(out, &[handle])?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::GetCaps。渡した大きさの分だけ書くが、先頭の大きさの語はいつも Direct3D 6 の 252 になる (guest/d3d6state.golden)。
/// D3DDEVICEDESC のどの版の大きさでもなければ E_INVALIDARG。
///
/// # Errors
///
/// 版の古い装置でないか、読み書きできない引数なら扱わない使い方。
pub fn get_caps_early(mut state: Surfaces<'_>, (this, hal, hel): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let rasterizer = state.table.any_device7(state.table.core_of(this.0))?.rasterizer;
    let edition = state.table.early_of(this.0)?.edition;
    let sizes = [state.word(hal)?, state.word(hel)?];
    if !sizes.iter().all(|size| [172, 204, 252].contains(size)) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let records = [record(hardware(rasterizer)), record(software(rasterizer, edition))];
    for ((out, size), bytes) in [hal, hel].into_iter().zip(sizes).zip(records) {
        state.put(out, bytes.get(..host_len(size)).ok_or(broken("能力の大きさ"))?)?;
    }
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::SetRenderState。0 は E_INVALIDARG。256 からと、テクスチャでない TEXTUREHANDLE は止まる。Direct3D 6 は 0 の TEXTUREHANDLE だけ受ける。
///
/// # Errors
///
/// 版の古い装置でないか、測っていない状態なら扱わない使い方。
pub fn set_render_state_early(state: Surfaces<'_>, (this, index, value): (ComObject, ValueType, Number)) -> Result<Answer, Halt> {
    const TEXTUREHANDLE: usize = 1;
    let refused = || Halt::Refused(DdrawCase::OtherEarlyState.into());
    let core = state.table.core_of(this.0);
    let index = usize::clamped(index.0);
    let bound = value.0 == 0 || (state.table.early_of(core)?.edition != Edition::Third && state.table.surface(state.table.handles.core_of(value.0)).is_ok());
    if index == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    const TEXTUREMAPBLEND: usize = 21;
    if index == TEXTUREMAPBLEND && !state.table.any_device7(core)?.rasterizer.draws_in_software() && !(1..=8).contains(&value.0) {
        return Err(refused());
    }
    if index == TEXTUREHANDLE && !bound {
        return Err(refused());
    }
    let slot = match index.checked_sub(LATER) {
        Some(at) => state.table.early_of_mut(core)?.later.get_mut(at),
        None => state.table.any_device7_mut(core)?.states.get_mut(index),
    };
    let old = core::mem::replace(slot.ok_or_else(refused)?, value.0);
    if old != value.0 {
        let rasterizer = state.table.any_device7(core)?.rasterizer;
        let put = Put { index: u32::try_from(index).map_err(|_| refused())?, value: value.0 };
        if is_followed(rasterizer, put) {
            state.table.early_of_mut(core)?.texels.follow(index, value.0);
        }
    }
    Ok(Answer::new(DD_OK))
}
