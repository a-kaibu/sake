//! オーバーレイと、面が持たない操作の方法 (実機の答えは ddrest.golden)。

use sake_winapi::args::{ComObject, Coord, DataLength, Flags, Param};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_ALREADYINITIALIZED, DDERR_NOTAOVERLAYSURFACE, E_INVALIDARG, E_NOTIMPL};
use crate::creation::DDSCAPS_VIDEOMEMORY;

/// 面であることを確かめてから、`value` を答える。
fn refused(state: &Surfaces<'_>, this: ComObject, value: u32) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    Ok(Answer::new(value))
}

/// 作ってある面なので DDERR_ALREADYINITIALIZED (引数に関わらない)。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn initialize_surface(state: Surfaces<'_>, (this, _dd, _desc): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    refused(&state, this, DDERR_ALREADYINITIALIZED)
}

/// NULL の記述か 0 でない旗は E_INVALIDARG。記述の差し替えは測っていない。
///
/// # Errors
///
/// 面でないか、記述を差し替える呼び出しなら扱わない使い方。
pub fn set_surface_desc(state: Surfaces<'_>, (this, desc, flags): (ComObject, Va, Flags)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    if desc.get() == 0 || flags.0 != 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    Err(Halt::Refused(DdrawCase::ReplaceDescription.into()))
}

/// E_NOTIMPL (古い規格の名残)。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn blt_batch(state: Surfaces<'_>, (this, _batch, _count, _flags): (ComObject, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    refused(&state, this, E_NOTIMPL)
}

/// オーバレイでない面なので E_INVALIDARG。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn add_overlay_dirty_rect(state: Surfaces<'_>, (this, _rect): (ComObject, Va)) -> Result<Answer, Halt> {
    refused(&state, this, E_INVALIDARG)
}

/// オーバレイでない面なので DDERR_NOTAOVERLAYSURFACE。失敗でも x と y には 0 を書く (ddrest.golden の gop-xy)。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_overlay_position(mut state: Surfaces<'_>, (this, x, y): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    state.put_words(x, &[0])?;
    state.put_words(y, &[0])?;
    Ok(Answer::new(DDERR_NOTAOVERLAYSURFACE))
}

/// オーバレイでない面なので DDERR_NOTAOVERLAYSURFACE。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn set_overlay_position(state: Surfaces<'_>, (this, _x, _y): (ComObject, Coord, Coord)) -> Result<Answer, Halt> {
    refused(&state, this, DDERR_NOTAOVERLAYSURFACE)
}

/// 呼び返しが NULL か flags が 3 を超えれば E_INVALIDARG。オーバレイの面は作れないので、一度も呼ばず DD_OK。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn enum_overlay_z_orders(state: Surfaces<'_>, (this, flags, _context, callback): (ComObject, Flags, Param, Va)) -> Result<Answer, Halt> {
    refused(&state, this, if callback.get() == 0 || flags.0 > 3 { E_INVALIDARG } else { DD_OK })
}

/// 引数の NULL は E_INVALIDARG。
///
/// # Errors
///
/// 面でないか、面を重ねる呼び出しなら扱わない使い方。
pub fn update_overlay(state: Surfaces<'_>, (this, source, target, _surface, _flags, _fx): (ComObject, ComObject, ComObject, ComObject, Flags, Va)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    if source.0 == 0 || target.0 == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    Err(Halt::Refused(DdrawCase::OverlayInUse.into()))
}

/// flags 0 なら、ビデオメモリの面は DD_OK、システムメモリの面は E_NOTIMPL。ほかの旗は E_INVALIDARG (ddslots.golden)。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn update_overlay_display(state: Surfaces<'_>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    let video = state.table.surface(this.0)?.is(DDSCAPS_VIDEOMEMORY);
    Ok(Answer::new(match (flags.0, video) {
        (0, true) => DD_OK,
        (0, false) => E_NOTIMPL,
        (1.., _) => E_INVALIDARG,
    }))
}

/// オーバレイでない面なので DDERR_NOTAOVERLAYSURFACE。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn update_overlay_z_order(state: Surfaces<'_>, (this, _flags, _reference): (ComObject, Flags, ComObject)) -> Result<Answer, Halt> {
    refused(&state, this, DDERR_NOTAOVERLAYSURFACE)
}
