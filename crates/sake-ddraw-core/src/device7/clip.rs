//! クリップの状態と面、情報の問い合わせ。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::args::{ComObject, DataLength, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::codes::{D3DERR_INVALID_DEVICE_INFO, DD_OK, E_FAIL, E_INVALIDARG};
use crate::devices::Edition;


/// flags 2・記憶した status・x/y の extents の 6 つの DWORD を書いて DD_OK。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_clip_status(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (status, [x1, x2, y1, y2]) = state.table.device7(this.0)?.clip_status;
    state.put_words(out, &[2, status, x1, x2, y1, y2])?;
    Ok(Answer::new(DD_OK))
}

/// flags に 0x3 の外のビット (版 3 は 4) があれば状態を変えず E_INVALIDARG。ビット 1 なら status を、ビット 2 (版 1・2 は 2 と 4) なら x/y の
/// extents を記憶して DD_OK (実機: d3d7clip.golden, d3d6count.golden)。
///
/// # Errors
///
/// 装置でないか、読めない入力なら扱わない使い方。
pub fn set_clip_status(mut state: Surfaces<'_>, (this, ptr): (ComObject, Va)) -> Result<Answer, Halt> {
    state.table.device7(this.0)?;
    let [flags, status] = state.words(ptr)?;
    let (refused, ranged) = match state.table.device7(this.0)?.early.as_ref().map(|early| early.edition) {
        None => (!3, 2),
        Some(Edition::Third) => (4, 2),
        Some(Edition::First { .. } | Edition::Second) => (0, 6),
    };
    if flags & refused != 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let extents: [u32; 4] = if flags & ranged != 0 { state.words(Va::new(ptr.get().saturating_add(8)))? } else { [0; 4] };
    let device = state.table.device7_mut(this.0)?;
    if flags & 1 != 0 {
        device.clip_status.0 = status;
    }
    if flags & ranged != 0 {
        device.clip_status.1 = extents;
    }
    Ok(Answer::new(DD_OK))
}

/// index の面に 4 つの float のビットを記憶して DD_OK。実機は index を検査しない (d3d7clip.golden の cp-set99)。
///
/// # Errors
///
/// 装置でないか、読めない入力なら扱わない使い方。
pub fn set_clip_plane(mut state: Surfaces<'_>, (this, index, ptr): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    state.table.device7(this.0)?;
    let plane: [u32; 4] = state.words(ptr)?;
    let device = state.table.device7_mut(this.0)?;
    if let Some(entry) = device.clip_planes.iter_mut().find(|(at, _)| *at == index.0) {
        entry.1 = plane;
    } else {
        device.clip_planes.push((index.0, plane));
    }
    Ok(Answer::new(DD_OK))
}

/// 記憶した index の面を書いて DD_OK。未設定の面は 0 (実機: d3d7clip.golden の cpd*)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_clip_plane(mut state: Surfaces<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let planes = &state.table.device7(this.0)?.clip_planes;
    let plane = planes.iter().find(|(at, _)| *at == index.0).map(|(_, plane)| *plane).absent(Absent::Windows("d3d7clip"), [0_u32; 4]);
    state.put_words(out, &plane)?;
    Ok(Answer::new(DD_OK))
}

/// size 0 は D3DERR_INVALID_DEVICE_INFO (0x88760082)。それ以外は出力を 0 で埋め、info 1 から 3 は 1 (S_FALSE)、他は E_FAIL
/// (実機: d3d7load.golden — RGB エミュレーションは texture manager の情報を持たない)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_info(mut state: Surfaces<'_>, (this, info, out, size): (ComObject, ValueType, Va, DataLength)) -> Result<Answer, Halt> {
    state.table.device7(this.0)?;
    if size.0 == 0 {
        return Ok(Answer::new(D3DERR_INVALID_DEVICE_INFO));
    }
    let zeros = vec![0_u8; host_len(size.0)];
    state.put(out, &zeros)?;
    Ok(Answer::new(if (1..=3).contains(&info.0) { 1 } else { E_FAIL }))
}

/// DD_OK (実機: d3d7misc.golden の preload — NULL でも頂点バッファでも)。
///
/// # Errors
///
/// 装置でなければ扱わない使い方。
pub fn pre_load(state: Surfaces<'_>, (this, _object): (ComObject, ComObject)) -> Result<Answer, Halt> {
    state.table.device7(this.0)?;
    Ok(Answer::new(DD_OK))
}
