//! IDirect3DDevice の行列の方法と Initialize。行列の表の計算は [`crate::matrices`]。

use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::broken;
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_ALREADYINITIALIZED, E_INVALIDARG};
use crate::matrices::{Matrices, Refusal};

/// 装置の行列の表。
fn held<'a>(state: &'a mut Surfaces<'_>, this: ComObject) -> Result<&'a mut Matrices, Halt> {
    Ok(&mut state.table.early_mut(this.0)?.matrices)
}

/// 断る理由の答え。知らない番号は実行を止める。
fn answered(refusal: Refusal) -> Result<Answer, Halt> {
    match refusal {
        Refusal::Zero => Ok(Answer::new(E_INVALIDARG)),
        Refusal::Unknown => Err(Halt::Refused(DdrawCase::UnknownMatrix.into())),
    }
}

/// IDirect3DDevice::Initialize。作った装置は初期化済み。
///
/// # Errors
///
/// 返さない。
pub const fn initialize_device_first(_state: Surfaces<'_>, (_this, _direct3d, _guid, _desc): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(DDERR_ALREADYINITIALIZED))
}

/// IDirect3DDevice::CreateMatrix。
///
/// # Errors
///
/// 版 1 の装置でないか、書けない出力先なら扱わない使い方。
pub fn create_matrix(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let handle = held(&mut state, this)?.create().ok_or(broken("行列の番号"))?;
    state.put(out, &handle.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice::SetMatrix。
///
/// # Errors
///
/// 版 1 の装置でないか、読めない入力か知らない番号なら扱わない使い方。
pub fn set_matrix(mut state: Surfaces<'_>, (this, handle, data): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let words = state.words(data)?;
    match held(&mut state, this)?.set(handle.0, words) {
        Ok(()) => Ok(Answer::new(DD_OK)),
        Err(refusal) => answered(refusal),
    }
}

/// IDirect3DDevice::GetMatrix。断るときは出力を書かない。
///
/// # Errors
///
/// 版 1 の装置でないか、書けない出力先か知らない番号なら扱わない使い方。
pub fn get_matrix(mut state: Surfaces<'_>, (this, handle, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    match held(&mut state, this)?.get(handle.0) {
        Ok(words) => {
            state.put_words(out, &words)?;
            Ok(Answer::new(DD_OK))
        }
        Err(refusal) => answered(refusal),
    }
}

/// IDirect3DDevice::DeleteMatrix。
///
/// # Errors
///
/// 版 1 の装置でないか、知らない番号なら扱わない使い方。
pub fn delete_matrix(mut state: Surfaces<'_>, (this, handle): (ComObject, Index)) -> Result<Answer, Halt> {
    match held(&mut state, this)?.delete(handle.0) {
        Ok(()) => Ok(Answer::new(DD_OK)),
        Err(refusal) => answered(refusal),
    }
}
