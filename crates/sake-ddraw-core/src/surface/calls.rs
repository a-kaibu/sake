//! 面の状態を問い合わせる関数と、面に持たせる値 (一意の値・LOD・優先度・私有データ)。
//!
//! 実機の答えは guest/ddsurfq.golden。

use sake_winapi::args::{ComObject, DataLength, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS, DDERR_MOREDATA, DDERR_NOTFOUND, E_INVALIDARG};
use crate::creation::DDSCAPS_TEXTURE;
use crate::surface::describe;
use crate::wire::{Caps2, Layout};

/// 一意さの数をひとつ増やして DD_OK。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn change_uniqueness_value(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.table.surface_mut(this.0)?.rewritten();
    Ok(Answer::new(DD_OK))
}

/// 面の一意さの数 (1 から) を書いて DD_OK。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_uniqueness_value(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let uniqueness = state.table.surface(this.0)?.uniqueness;
    state.put(out, &uniqueness.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// LOD と Priority の共通の答え。実機: オフスクリーン面は DDERR_INVALIDOBJECT、システムメモリのテクスチャは E_INVALIDARG。
fn lod_or_priority(state: &Surfaces<'_>, this: ComObject) -> Result<Answer, Halt> {
    let texture = state.table.surface(this.0)?.is(DDSCAPS_TEXTURE);
    Ok(Answer::new(if texture { E_INVALIDARG } else { DDERR_INVALIDOBJECT }))
}

/// GetLOD と GetPriority。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn get_lod_or_priority(state: Surfaces<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    lod_or_priority(&state, this)
}

/// SetLOD と SetPriority。オフスクリーンへの SetPriority は実機が壊れるので、ほかと同じ答えにする。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn set_lod_or_priority(state: Surfaces<'_>, (this, _value): (ComObject, Number)) -> Result<Answer, Halt> {
    lod_or_priority(&state, this)
}

/// ユーザーのデータを GUID の鍵に貼り付けて DD_OK。
///
/// # Errors
///
/// 面でないか、持ち主や中身の寿命を変える旗か、読めないデータなら扱わない使い方。
pub fn set_private_data(mut state: Surfaces<'_>, (this, key, data, size, flags): (ComObject, Va, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    if flags.0 != 0 {
        return Err(Halt::Refused(DdrawCase::OtherFlags.into()));
    }
    let key = guid(&mut state, key)?;
    let bytes = state.read(data, sake_num::host_len(size.0))?;
    state.table.surface_mut(this.0)?.private_data.insert(key, bytes);
    Ok(Answer::new(DD_OK))
}

/// GUID を読む。
fn guid(state: &mut Surfaces<'_>, at: Va) -> Result<[u8; 16], Halt> {
    let bytes = state.read(at, 16)?;
    match bytes.first_chunk() {
        Some(guid) => Ok(*guid),
        None => Err(Halt::Refused(DdrawCase::UnreadableArgs.into())),
    }
}

/// 鍵のデータと大きさを写して DD_OK。無ければ DDERR_NOTFOUND、渡された大きさが足りなければ要る大きさだけを書いて DDERR_MOREDATA。
///
/// # Errors
///
/// 面でないか、触れられない番地なら扱わない使い方。
pub fn get_private_data(mut state: Surfaces<'_>, (this, key, out, size): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    let key = guid(&mut state, key)?;
    let Some(bytes) = state.table.surface(this.0)?.private_data.get(&key).cloned() else {
        return Ok(Answer::new(DDERR_NOTFOUND));
    };
    let Ok(needed) = u32::try_from(bytes.len()) else { return Err(Halt::Refused(DdrawCase::UnreadableArgs.into())) };
    let room = state.word(size)?;
    state.put(size, &needed.to_le_bytes())?;
    let result = private_room(needed, room);
    if result == DD_OK {
        state.put(out, &bytes)?;
    }
    Ok(Answer::new(result))
}

/// 面に付けた `needed` バイトのデータを、`room` バイトの場所へ写すときの戻り値。
///
/// # 契約
/// - 後: 足りれば DD_OK、足りなければ DDERR_MOREDATA @kani(ddraw_private_data_needs_room) @test(sake::guests ddsurfq::the_default_host_matches_windows)
const fn private_room(needed: u32, room: u32) -> u32 {
    if room < needed { DDERR_MOREDATA } else { DD_OK }
}

/// 鍵のデータを外して DD_OK。無ければ DDERR_NOTFOUND。
///
/// # Errors
///
/// 面でないか、読めない鍵なら扱わない使い方。
pub fn free_private_data(mut state: Surfaces<'_>, (this, key): (ComObject, Va)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    let key = guid(&mut state, key)?;
    let found = state.table.surface_mut(this.0)?.private_data.remove(&key).is_some();
    Ok(Answer::new(if found { DD_OK } else { DDERR_NOTFOUND }))
}

/// IsLost と Restore。表示の形式を変えないので、主面もシステムメモリとビデオメモリの面も失われず、戻すものも無い。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn keep(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    Ok(Answer::new(DD_OK))
}

/// 転送は全部同期なので終わっている。実機: flags 1 (DDBLT WAIT) か 2 なら DD_OK、0 なら E_INVALIDARG。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn get_blt_status(state: Surfaces<'_>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    Ok(Answer::new(if flags.0 == 0 { E_INVALIDARG } else { DD_OK }))
}

/// PageLock。実機: flags 0 なら DD_OK、他は E_INVALIDARG。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn page_lock(state: Surfaces<'_>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    Ok(Answer::new(if flags.0 == 0 { DD_OK } else { E_INVALIDARG }))
}

/// PageUnlock。[`page_lock`] と同じ答え。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn page_unlock(state: Surfaces<'_>, args: (ComObject, Flags)) -> Result<Answer, Halt> {
    page_lock(state, args)
}

/// 面の画素の形式を DDPIXELFORMAT に書いて DD_OK。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_pixel_format(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let described = state.table.surface(this.0)?.described;
    state.put(out, &described.bytes())?;
    Ok(Answer::new(DD_OK))
}

/// GetSurfaceDesc と同じ性質を、呼んだ版の DDSCAPS2 (16 バイト) か DDSCAPS (4 バイト) で書いて DD_OK。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn surface_get_caps(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = state.table.surface_version(this.0)?.caps_words();
    let Caps2 { caps, caps2, caps3, caps4 } = state.table.surface(this.0)?.caps;
    let bytes: Vec<u8> = [caps, caps2, caps3, caps4].iter().take(words).flat_map(|word| word.to_le_bytes()).collect();
    state.put(out, &bytes)?;
    Ok(Answer::new(DD_OK))
}

/// 画素の番地を 0 にした面の記述を書いて DD_OK。dwSize が呼んだ版の記述の大きさでなければ、何も書かず E_INVALIDARG。
///
/// # Errors
///
/// 面でないか、触れられない番地なら扱わない使い方。
pub fn get_surface_desc(mut state: Surfaces<'_>, (this, desc): (ComObject, Va)) -> Result<Answer, Halt> {
    let form = state.table.surface_version(this.0)?.form();
    if state.word(desc)? != form.size() {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let described = describe(state.table.surface(this.0)?, 0, form);
    let bytes = described.bytes_of(form);
    state.put(desc, &bytes)?;
    Ok(Answer::new(DD_OK))
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// GetFlipStatus。実機: 旗が 0 だと DDERR_INVALIDPARAMS、1 だと DD_OK (ddflip.golden)。
///
/// # Errors
///
/// 面でなければ扱わない使い方。
pub fn get_flip_status(state: Surfaces<'_>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    state.table.surface(this.0)?;
    Ok(Answer::new(if flags.0 == 0 { DDERR_INVALIDPARAMS } else { DD_OK }))
}

/// GetDDInterface。面を作った DirectDraw のインターフェイスを渡す。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。参照の数があふれれば上限。
pub fn get_dd_interface(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let maker = state.table.surface(this.0)?.owner.face;
    state.lend(out, ComObject(maker))?;
    Ok(Answer::new(DD_OK))
}
