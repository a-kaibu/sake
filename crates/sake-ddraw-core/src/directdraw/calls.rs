//! IDirectDraw の、表示装置を作り直さない方法と、参照を増やす方法。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::args::{ComObject, Flags, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::mode::{DEFAULT_MODE, NOW_RATE, Shown, mode_desc};
use crate::borrow::Surfaces;
use crate::caps;
use crate::cases::DdrawCase;
use crate::codes::{CO_E_NOTINITIALIZED, DD_OK, DDERR_ALREADYINITIALIZED, DDERR_INVALIDPARAMS, DDERR_NOEXCLUSIVEMODE, DDERR_NOTFOUND, E_INVALIDARG, E_NOTIMPL};
use crate::faces::DrawVersion;
use crate::objects::Kind;

mod identity;
use identity::DEVICE_IDENTIFIER;

/// DirectDraw の本体 `this` の確かめの後、`out` へ語 `word` を書いて DD_OK。
fn answer_word(mut state: Surfaces<'_>, this: ComObject, out: Va, word: u32) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    state.put_words(out, &[word])?;
    Ok(Answer::new(DD_OK))
}

/// IUnknown::AddRef。参照を一つ増やし、増やした後の数を返す。
///
/// # Errors
///
/// DirectDraw のオブジェクトでなければ扱わない使い方。参照の数があふれれば上限。
pub fn add_ref(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(state.table.retain(this, 1)?))
}

/// IDirectDraw7::GetMonitorFrequency。SetDisplayMode で決めていればその周波数、決めていなければ参照機の答えの 100 Hz。
///
/// # Errors
///
/// DirectDraw の本体でないか、書けない出力先なら扱わない使い方。
pub fn get_monitor_frequency(state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let rate = state.table.directdraw(this.0)?.display.mode.map(|shown| shown.rate);
    answer_word(state, this, out, rate.absent(Absent::Unset, 0x64))
}

/// IDirectDraw7::GetScanLine。走査線の番号は時刻で変わるので、戻り値だけを合わせて 0 を書く。
///
/// # Errors
///
/// DirectDraw の本体でないか、書けない出力先なら扱わない使い方。
pub fn get_scan_line(state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    answer_word(state, this, out, 0)
}

/// IDirectDraw7::GetVerticalBlankStatus。垂直帰線の状態は時刻で変わるので、戻り値だけを合わせて 0 を書く。
///
/// # Errors
///
/// DirectDraw の本体でないか、書けない出力先なら扱わない使い方。
pub fn get_vertical_blank_status(state: Surfaces<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    get_scan_line(state, args)
}

/// IDirectDraw7::WaitForVerticalBlank。実機: 0 と 8 は DDERR_INVALIDPARAMS、1 (BLOCKBEGIN) は DD_OK、2 (BLOCKEND) は E_NOTIMPL
/// (ddflip.golden)。
///
/// # Errors
///
/// DirectDraw の本体でなければ扱わない使い方。
pub fn wait_for_vertical_blank(state: Surfaces<'_>, (this, flags, _event): (ComObject, Flags, Handle)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    Ok(Answer::new(match flags.0 {
        1 => DD_OK,
        2 => E_NOTIMPL,
        _ => DDERR_INVALIDPARAMS,
    }))
}

/// IDirectDraw7::GetFourCCCodes。実機どおり DD_OK で、個数は呼んだ側の値のまま。
///
/// # Errors
///
/// DirectDraw の本体でなければ扱わない使い方。
pub fn get_four_cc_codes(state: Surfaces<'_>, (this, _count, _codes): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    Ok(Answer::new(DD_OK))
}

/// IDirectDraw7::GetAvailableVidMem。実機 (ddenum.golden): free は total よりちょうど 0xe10000 少ない。
///
/// # Errors
///
/// DirectDraw の本体でないか、読み書きできない引数なら扱わない使い方。
pub fn get_available_vid_mem(mut state: Surfaces<'_>, (this, caps, total, free): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    let (total_bytes, free_bytes): (u32, u32) = if state.word(caps)? & 0x1000 != 0 { (0xffff_0000, 0xff1e_0000) } else { (0xc000_0000, 0xbf1f_0000) };
    state.put_words(total, &[total_bytes])?;
    state.put_words(free, &[free_bytes])?;
    Ok(Answer::new(DD_OK))
}

/// IDirectDraw7::Compact。排他でなければ DDERR_NOEXCLUSIVEMODE、排他なら縮めるものの無いエミュレーションでは DD_OK (ddrest.golden)。
///
/// # Errors
///
/// DirectDraw の本体でなければ扱わない使い方。
pub fn compact(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(if state.table.directdraw(this.0)?.exclusive { DD_OK } else { DDERR_NOEXCLUSIVEMODE }))
}

/// IDirectDraw7::Initialize。CoCreateInstance で作った本体なら初期化して DD_OK、ほかは GUID に関わらず
/// DDERR_ALREADYINITIALIZED (ddrest.golden)。
///
/// # Errors
///
/// DirectDraw の本体でなければ扱わない使い方。
pub fn initialize_dd(state: Surfaces<'_>, (this, _guid): (ComObject, Va)) -> Result<Answer, Halt> {
    if state.table.uninitialized(this.0) {
        let core = state.table.core_of(this.0);
        if let Kind::Device(device) = state.table.kind_mut(core)? {
            device.pending = false;
        }
        return Ok(Answer::new(DD_OK));
    }
    state.table.directdraw(this.0)?;
    Ok(Answer::new(DDERR_ALREADYINITIALIZED))
}

/// IDirectDraw7::TestCooperativeLevel。
///
/// # Errors
///
/// DirectDraw の本体でないか、協調レベルを決める前なら扱わない使い方。
pub fn test_cooperative_level(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    if state.table.directdraw(this.0)?.level.is_none() {
        return Err(Halt::Refused(DdrawCase::QueryBeforeCooperativeLevel.into()));
    }
    Ok(Answer::new(DD_OK))
}

/// IDirectDraw7::FlipToGDISurface。
///
/// # Errors
///
/// DirectDraw の本体でなければ扱わない使い方。
pub fn flip_to_gdi_surface(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    Ok(Answer::new(DDERR_NOTFOUND))
}

/// IDirectDraw7::GetDisplayMode。今の表示モードを、呼んだ版の形の記述で書く。
///
/// # Errors
///
/// DirectDraw の本体でないか、書けない出力先なら扱わない使い方。
pub fn get_display_mode(mut state: Surfaces<'_>, (this, desc): (ComObject, Va)) -> Result<Answer, Halt> {
    if state.table.uninitialized(this.0) {
        return Ok(Answer::new(CO_E_NOTINITIALIZED));
    }
    // 実機の答え (ddcaps.golden): dwFlags=0x4100e。縦横と深さは SetDisplayMode で変わる (ddmode.golden)。
    let shown = state.table.directdraw(this.0)?.display.mode.absent(Absent::Unset, Shown { mode: DEFAULT_MODE, rate: NOW_RATE });
    let form = state.table.draw_version(this.0)?.surface().form();
    state.put(desc, &mode_desc(shown, form)?)?;
    Ok(Answer::new(DD_OK))
}

/// IDirectDraw7::GetDeviceIdentifier。参照機の識別 (nvldumd.dll・NVIDIA GeForce RTX 2080 Ti) を、呼んだ版の構造の大きさだけ書く。
///
/// # Errors
///
/// DirectDraw の本体でないか、書けない出力先なら扱わない使い方。
pub fn get_device_identifier(mut state: Surfaces<'_>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Answer, Halt> {
    state.table.directdraw(this.0)?;
    if out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    // 大きさの欄の無い構造。IDirectDraw7 だけが、最後に dwWHQLLevel を持つ (ddlisted.golden)。
    let size = match state.table.draw_version(this.0)? {
        DrawVersion::First | DrawVersion::Second | DrawVersion::Fourth => 0x428,
        DrawVersion::Seventh => 0x42c,
    };
    let mut bytes = vec![0u8; host_len(size)];
    caps::fill(&mut bytes, host_len(size), DEVICE_IDENTIFIER);
    state.put(out, &bytes)?;
    Ok(Answer::new(DD_OK))
}
