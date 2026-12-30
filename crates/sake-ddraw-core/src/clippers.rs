//! クリッパ: ウィンドウの問い合わせと、切り抜き列。

use sake_num::{Absent, OrAbsent as _, guid};
use sake_raster::surface::plane::Rect;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_ALREADYINITIALIZED, DDERR_NOCLIPLIST, DDERR_NOCLIPPERATTACHED, E_INVALIDARG, E_NOINTERFACE};
use crate::objects::Kind;
use crate::planes::ClipList;
use crate::sizes;

/// IDirectDrawClipper の IID。
const IID_CLIPPER: [u8; 16] = guid(0x6C14DB85_A733_11CE_A521_0020AF0BE560);
/// IUnknown の IID。
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);

/// クリッパのウィンドウ (決めていなければ NULL) を書いて DD_OK。
///
/// # Errors
///
/// クリッパでないか、書けない出力先なら扱わない使い方。
pub fn get_hwnd(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let hwnd = state.table.clipper_mut(this.0)?.hwnd.map(|hwnd| hwnd.0).absent(Absent::Unset, 0);
    state.put(out, &hwnd.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// クリッパの矩形をリストのものにして DD_OK。NULL のリストは外す。
///
/// # Errors
///
/// クリッパでない、旗が 0 でない、RGNDATA の頭が違う、読めないリストなら扱わない使い方。
pub fn set_clip_list(mut state: Surfaces<'_>, (this, list, flags): (ComObject, Va, Flags)) -> Result<Answer, Halt> {
    if flags.0 != 0 {
        return Err(Halt::Refused(DdrawCase::OtherFlags.into()));
    }
    // 実機: NULL のリストは DD_OK (ddobj.golden の clip-setlist)。
    if list.get() == 0 {
        state.table.clipper_mut(this.0)?.list = None;
        return Ok(Answer::new(DD_OK));
    }
    let refused = || Halt::Refused(DdrawCase::RegionDataWrongHeaderOrType.into());
    let size = state.word(list)?;
    let kind = state.word(Va::new(list.get().checked_add(4).ok_or_else(refused)?))?;
    let count = state.word(Va::new(list.get().checked_add(8).ok_or_else(refused)?))?;
    if size != 32 || kind != 1 {
        return Err(refused());
    }
    // RGNDATAHEADER の rcBound と、続く矩形の列。頭の 16 バイトは読んだ語で、rcBound はその後。
    let bytes = state.read(list, sake_num::host_len(sizes::region(count).ok_or_else(refused)?))?;
    let (bound, rects) = bytes.as_chunks::<16>().0.get(1..).and_then(<[[u8; 16]]>::split_first).ok_or_else(refused)?;
    let held = ClipList { bound: Rect::from_bytes(*bound), rects: rects.iter().map(|rect| Rect::from_bytes(*rect)).collect() };
    state.table.clipper_mut(this.0)?.list = Some(held);
    Ok(Answer::new(DD_OK))
}

/// 出力が NULL なら大きさを、そうでなければ RGNDATA を書いて DD_OK。全体を囲む矩形も矩形も決めたとおり (実機: ddclip.golden の list)。
///
/// # Errors
///
/// クリッパでないか、書けない出力先なら扱わない使い方。
pub fn get_clip_list(mut state: Surfaces<'_>, (this, _rect, out, size): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let Some(ClipList { bound, rects }) = state.table.clipper_mut(this.0)?.list.clone() else { return Ok(Answer::new(DDERR_NOCLIPLIST)) };
    let refused = || Halt::Refused(DdrawCase::RegionDataWrongHeaderOrType.into());
    let count = u32::try_from(rects.len()).map_err(|_| refused())?;
    let needed = sizes::region(count).ok_or_else(refused)?;
    if out.get() != 0 {
        let header = sizes::region_header(count).ok_or_else(refused)?;
        let mut bytes: Vec<u8> = header.iter().flat_map(|word| word.to_le_bytes()).collect();
        for rect in std::iter::once(&bound).chain(&rects) {
            bytes.extend_from_slice(&rect.bytes());
        }
        state.put(out, &bytes)?;
    }
    state.put(size, &needed.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// 出力先が NULL なら E_INVALIDARG。IDirectDrawClipper か IUnknown なら参照を増やして自らを返し DD_OK、他は E_NOINTERFACE。
///
/// # Errors
///
/// クリッパでないか、触れられない番地なら扱わない使い方。
pub fn query_interface_clipper(mut state: Surfaces<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.table.clipper_mut(this.0)?;
    // 実機: NULL の出力先は E_INVALIDARG (ddobj.golden の clip-qi-null)。
    if out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let wanted = state.read(iid, 16)?;
    if wanted != IID_CLIPPER && wanted != IID_IUNKNOWN {
        return Ok(Answer::new(E_NOINTERFACE));
    }
    state.lend(out, this)?;
    Ok(Answer::new(DD_OK))
}

/// CoCreateInstance で作ったクリッパは DD_OK で使えるようになる。作ってあるクリッパは DDERR_ALREADYINITIALIZED。
///
/// # Errors
///
/// クリッパでなければ扱わない使い方。
pub fn initialize_clipper(state: Surfaces<'_>, (this, _dd, _flags): (ComObject, ComObject, Flags)) -> Result<Answer, Halt> {
    if let Kind::Clipper(clipper) = state.table.kind_mut(this.0)?
        && clipper.pending
    {
        clipper.pending = false;
        return Ok(Answer::new(DD_OK));
    }
    state.table.clipper_mut(this.0)?;
    // 実機: 引数に関わらず 0x88760005 (ddobj.golden の clip-init-null/dd)。
    Ok(Answer::new(DDERR_ALREADYINITIALIZED))
}

/// 出力先が NULL なら E_INVALIDARG。ほかは 1 を書いて DD_OK (実機: リストの無い新しいクリッパでも 1、ddobj.golden)。
///
/// # Errors
///
/// クリッパでないか、書けない出力先なら扱わない使い方。
pub fn is_clip_list_changed(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    state.table.clipper_mut(this.0)?;
    if out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.put(out, &1u32.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// 面に付けたクリッパの番地を書き、参照を一つ増やして DD_OK。付けていなければ DDERR_NOCLIPPERATTACHED。
///
/// # Errors
///
/// 面でないか、書けない出力先なら扱わない使い方。
pub fn get_clipper(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Some(clipper) = state.table.surface(this.0)?.clipper else { return Ok(Answer::new(DDERR_NOCLIPPERATTACHED)) };
    state.lend(out, ComObject(clipper))?;
    Ok(Answer::new(DD_OK))
}

#[cfg(test)]
mod tests;
