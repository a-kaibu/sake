//! IDirect3DDevice2・3 と IDirect3DViewport3 の、ビューポートと光の付け外し。

use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt};

use super::{Unlink, Unlinking};
use crate::borrow::Surfaces;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::devices::Edition;
use crate::release::Free;

/// 既にビューポートを照らす光。
const D3DERR_LIGHTHASVIEWPORT: u32 = 0x8876_02EF;
/// ビューポートの光でない。
const D3DERR_LIGHTNOTINTHISVIEWPORT: u32 = 0x8876_02F0;

/// IDirect3DDevice2・3::AddViewport。既にどれかの装置に付いていれば E_INVALIDARG。
///
/// # Errors
///
/// 版の古い装置かビューポートでなければ扱わない使い方。
pub fn add_viewport(state: Surfaces<'_>, (this, view): (ComObject, ComObject)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    state.table.early_of(core)?;
    if state.table.viewport(view.0)?.device.is_some() {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.table.retain(view, 1)?;
    state.table.viewport_mut(view.0)?.device = Some(core);
    state.table.early_of_mut(core)?.viewports.push(view.0);
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::DeleteViewport。
///
/// 実機: 選んでいるビューポートを外すと選んだものは無くなるが、Direct3D 5 の装置は、選んだときに増やした参照を手放さない
/// (guest/d3d6view.golden の delete)。
pub struct Delete;

impl Unlinking for Delete {
    type Args = (ComObject, ComObject);

    fn unlink(state: Surfaces<'_>, (this, view): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        let core = state.table.core_of(this.0);
        let early = state.table.early_of_mut(core)?;
        if !early.viewports.contains(&view.0) {
            return Ok(E_INVALIDARG);
        }
        early.viewports.retain(|at| *at != view.0);
        let chosen = early.current == Some(view.0);
        if chosen {
            early.current = None;
        }
        let twice = chosen && early.edition == Edition::Third;
        state.table.viewport_mut(view.0)?.device = None;
        if twice {
            state.table.release(view, 1, freed)?;
        }
        state.table.release(view, 1, freed)?;
        Ok(DD_OK)
    }
}

/// IDirect3DDevice2・3::SetCurrentViewport。この装置に付いていなければ E_INVALIDARG。
pub struct Choose;

impl Unlinking for Choose {
    type Args = (ComObject, ComObject);

    fn unlink(state: Surfaces<'_>, (this, view): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        let core = state.table.core_of(this.0);
        if !state.table.early_of(core)?.viewports.contains(&view.0) {
            return Ok(E_INVALIDARG);
        }
        state.table.retain(view, 1)?;
        if let Some(before) = state.table.early_of_mut(core)?.current.replace(view.0) {
            state.table.release(ComObject(before), 1, freed)?;
        }
        Ok(DD_OK)
    }
}

/// IDirect3DViewport3::AddLight。既にどれかのビューポートに付いていれば D3DERR_LIGHTHASVIEWPORT。
///
/// # Errors
///
/// ビューポートか光でなければ扱わない使い方。
pub fn add_light(state: Surfaces<'_>, (this, lamp): (ComObject, ComObject)) -> Result<Answer, Halt> {
    state.table.viewport(this.0)?;
    let light = state.table.light_mut(lamp.0)?;
    if light.viewport.is_some() {
        return Ok(Answer::new(D3DERR_LIGHTHASVIEWPORT));
    }
    light.viewport = Some(this.0);
    state.table.retain(lamp, 1)?;
    state.table.viewport_mut(this.0)?.lights.push(lamp.0);
    Ok(Answer::new(DD_OK))
}

/// IDirect3DViewport3::DeleteLight。このビューポートの光でなければ D3DERR_LIGHTNOTINTHISVIEWPORT。
pub struct DeleteLight;

impl Unlinking for DeleteLight {
    type Args = (ComObject, ComObject);

    fn unlink(state: Surfaces<'_>, (this, lamp): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        let view = state.table.viewport_mut(this.0)?;
        if !view.lights.contains(&lamp.0) {
            return Ok(D3DERR_LIGHTNOTINTHISVIEWPORT);
        }
        view.lights.retain(|at| *at != lamp.0);
        state.table.light_mut(lamp.0)?.viewport = None;
        state.table.release(lamp, 1, freed)?;
        Ok(DD_OK)
    }
}

/// IDirect3DDevice2・3::DeleteViewport の行。
pub type DeleteViewport = Unlink<Delete>;
/// IDirect3DDevice2・3::SetCurrentViewport の行。
pub type SetCurrentViewport = Unlink<Choose>;
/// IDirect3DViewport3::DeleteLight の行。
pub type DeleteViewportLight = Unlink<DeleteLight>;

#[cfg(test)]
mod tests;
