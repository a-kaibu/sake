//! IDirect3DViewport の視野と背景、装置のビューポートの並びの問い合わせ。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::Size;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_NOCURRENTVIEWPORT, D3DERR_VIEWPORTDATANOTSET, D3DERR_VIEWPORTHASNODEVICE, DD_OK, E_INVALIDARG, E_NOINTERFACE};
use crate::objects::{Kind, Table};
use crate::scene::Viewport;
use crate::view::{Part, Walk, Window, fits, walked};

/// D3DVIEWPORT と D3DVIEWPORT2 の大きさ。
const SIZE: u32 = 44;

/// 視野の構造の形。
#[derive(Clone, Copy)]
enum Form {
    /// D3DVIEWPORT。
    Scaled,
    /// D3DVIEWPORT2。
    Boxed,
}

impl Table {
    /// ビューポート `this` の状態。
    ///
    /// # Errors
    ///
    /// ビューポートでなければ扱わない使い方。
    pub fn viewport(&self, this: u32) -> Result<&Viewport, Halt> {
        let Kind::Viewport(viewport) = self.kind(this)? else { return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())) };
        Ok(viewport)
    }

    /// [`Table::viewport`] の書き換える形。
    ///
    /// # Errors
    ///
    /// ビューポートでなければ扱わない使い方。
    pub fn viewport_mut(&mut self, this: u32) -> Result<&mut Viewport, Halt> {
        let Kind::Viewport(viewport) = self.kind_mut(this)? else { return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())) };
        Ok(viewport)
    }
}

/// `at` から `by` バイト先の番地。
const fn past(at: Va, by: u32) -> Va {
    Va::new(at.get().wrapping_add(by))
}

/// ビューポート `this` の視野を読む。D3DVIEWPORT の形は、決めていなければ深度の 0 と 1 だけを書く。
fn read_window(mut state: Surfaces<'_>, (this, out): (ComObject, Va), form: Form) -> Result<Answer, Halt> {
    let window = state.table.viewport(this.0)?.window;
    if state.word(out)? != SIZE {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let Some(window) = window else {
        if matches!(form, Form::Scaled) {
            state.put_words(past(out, 36), &[0, 0x3f80_0000])?;
        }
        return Ok(Answer::new(D3DERR_VIEWPORTDATANOTSET));
    };
    let words = match form {
        Form::Scaled => window.as_scaled(),
        Form::Boxed => window.as_boxed(),
    };
    state.put_words(past(out, 4), &words)?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DViewport3::GetViewport。
///
/// # Errors
///
/// ビューポートでないか、触れられない番地なら扱わない使い方。
pub fn get_viewport(state: Surfaces<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    read_window(state, args, Form::Scaled)
}

/// IDirect3DViewport3::GetViewport2。
///
/// # Errors
///
/// ビューポートでないか、触れられない番地なら扱わない使い方。
pub fn get_viewport2(state: Surfaces<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    read_window(state, args, Form::Boxed)
}

/// ビューポート `this` の視野を決める。装置に付いていなければ D3DERR_VIEWPORTHASNODEVICE、大きさが違うか、描画先からはみ出すか、
/// 空の視野なら E_INVALIDARG で前のまま。
fn write_window(mut state: Surfaces<'_>, (this, given): (ComObject, Va), form: Form) -> Result<Answer, Halt> {
    let Some(device) = state.table.viewport(this.0)?.device else { return Ok(Answer::new(D3DERR_VIEWPORTHASNODEVICE)) };
    if state.word(given)? != SIZE {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let [_, x, y, width, height, a, b, c, d, e, f] = state.words(given)?;
    let target = state.table.surface(state.table.any_device7(device)?.surface)?.plane;
    let area = [x, y, width, height];
    let inside = fits(area, Size { width: target.width(), height: target.height() });
    let window = match form {
        Form::Scaled => Window::scaled(area, [a, b]),
        Form::Boxed => Window::boxed(area, [a, b, c, d, e, f]),
    };
    let Some(window) = window.filter(|_| inside) else { return Ok(Answer::new(E_INVALIDARG)) };
    state.table.viewport_mut(this.0)?.window = Some(window);
    Ok(Answer::new(DD_OK))
}

/// IDirect3DViewport3::SetViewport。
///
/// # Errors
///
/// ビューポートでないか、読めない入力なら扱わない使い方。
pub fn set_viewport(state: Surfaces<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    write_window(state, args, Form::Scaled)
}

/// IDirect3DViewport3::SetViewport2。
///
/// # Errors
///
/// ビューポートでないか、読めない入力なら扱わない使い方。
pub fn set_viewport2(state: Surfaces<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    write_window(state, args, Form::Boxed)
}

/// IDirect3DViewport3::SetBackground。番号 0 は E_INVALIDARG。知らない番号は何もせず DD_OK。
///
/// # Errors
///
/// ビューポートでなければ扱わない使い方。
pub fn set_background(state: Surfaces<'_>, (this, handle): (ComObject, Number)) -> Result<Answer, Halt> {
    state.table.viewport(this.0)?;
    if handle.0 == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if matches!(state.table.kind(handle.0), Ok(Kind::Material(_))) {
        state.table.viewport_mut(this.0)?.background = Some(handle.0);
    }
    Ok(Answer::new(DD_OK))
}

/// IDirect3DViewport3::GetBackground。背景の番号と、有るかを書く。
///
/// # Errors
///
/// ビューポートでないか、書けない出力先なら扱わない使い方。
pub fn get_background(mut state: Surfaces<'_>, (this, out, valid): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let background = state.table.viewport(this.0)?.background;
    state.put_words(out, &[background.absent(Absent::Unset, 0)])?;
    state.put_words(valid, &[u32::from(background.is_some())])?;
    Ok(Answer::new(DD_OK))
}

/// 並びをたどった先をゲストへ渡す。尽きれば NULL を書いて DD_OK、たどれなければ NULL を書いて E_INVALIDARG。
fn hand(mut state: Surfaces<'_>, found: Option<u32>, out: Va) -> Result<Answer, Halt> {
    match found {
        Some(at) if at != 0 => {
            state.lend(out, ComObject(at))?;
            Ok(Answer::new(DD_OK))
        }
        Some(_) | None => {
            state.put_words(out, &[0])?;
            Ok(Answer::new(if found.is_some() { DD_OK } else { E_INVALIDARG }))
        }
    }
}

/// IDirect3DDevice2・3::NextViewport。
///
/// # Errors
///
/// 版の古い装置でないか、書けない出力先なら扱わない使い方。
pub fn next_viewport(state: Surfaces<'_>, (this, from, out, flag): (ComObject, ComObject, Va, Number)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let found = walked(&state.table.early_mut(core)?.viewports, Walk { from: from.0, flag: flag.0 });
    hand(state, found, out)
}

/// IDirect3DViewport3::NextLight。
///
/// # Errors
///
/// ビューポートでないか、書けない出力先なら扱わない使い方。
pub fn next_light(state: Surfaces<'_>, (this, from, out, flag): (ComObject, ComObject, Va, Number)) -> Result<Answer, Halt> {
    let found = walked(&state.table.viewport(this.0)?.lights, Walk { from: from.0, flag: flag.0 });
    hand(state, found, out)
}

/// IDirect3DViewport3::QueryInterface と IDirect3DLight・IDirect3DExecuteBuffer::QueryInterface。自分のインターフェイスだけを渡し、他は
/// NULL を書いて E_NOINTERFACE。
///
/// # Errors
///
/// その三つの物でないか、触れられない番地なら扱わない使い方。
pub fn query_interface_part(mut state: Surfaces<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let object = state.table.kind(this.0)?;
    let part = if matches!(object, Kind::Viewport(_)) {
        Part::Viewport
    } else if matches!(object, Kind::Light(_)) {
        Part::Light
    } else if matches!(object, Kind::ExecuteBuffer(_)) {
        Part::ExecuteBuffer
    } else {
        return Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()));
    };
    let mut wanted = [0; 16];
    wanted.copy_from_slice(&state.read(iid, 16)?);
    if !part.answers(&wanted) {
        state.put_words(out, &[0])?;
        return Ok(Answer::new(E_NOINTERFACE));
    }
    state.lend(out, this)?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::GetCurrentViewport。
///
/// # Errors
///
/// 版の古い装置でないか、書けない出力先なら扱わない使い方。
pub fn get_current_viewport(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let Some(view) = state.table.early_mut(core)?.current else { return Ok(Answer::new(D3DERR_NOCURRENTVIEWPORT)) };
    state.lend(out, ComObject(view))?;
    Ok(Answer::new(DD_OK))
}

#[cfg(test)]
mod tests;
