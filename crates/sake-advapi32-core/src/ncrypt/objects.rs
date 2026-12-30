//! 提供者とハンドルの関数。

use sake_cng_core::ncrypt::Flagged;
use sake_cng_core::storage::{self, INVALID_HANDLE, INVALID_PARAMETER, NULL_REF, SUCCESS};
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::{NcryptCase, ObjectHandle, View, give_handle, refused, refused_provider};

#[cfg(test)]
mod tests;

/// `NCryptOpenStorageProvider(提供者の出力先, 名前, 旗)`。
///
/// # 契約
/// - 拒む: 読めない名前、書けない出力先は `Refused`
/// - 後: 出力先が NULL なら INVALID_PARAMETER。他は [`storage::open_status`] の答えで、成功はハンドルを、失敗は 0 を書く。
///   最後のエラーは、成功なら 0 @test(sake::guests ncrypt::the_default_host_matches_windows)
/// - 失敗: ハンドルを開いた後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn open_storage_provider(mut view: View<'_>, (out, name, Flags(flags)): (HandleOut, Va, Flags)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(Answer::fail(WinError::SUCCESS, INVALID_PARAMETER));
    }
    let (mut cng, state) = view.parts(NcryptCase::UnreadableName);
    let name = cng.name_at(name)?;
    let status = storage::open_status(name.as_deref(), flags);
    let handle = if status == SUCCESS { state.providers.open().ok_or_else(|| refused(NcryptCase::HandlesExhausted))? } else { 0 };
    give_handle(&mut view.guest, out, handle)?;
    Ok(if status == SUCCESS { Answer::fail(WinError::SUCCESS, status) } else { Answer::new(status) })
}

/// `NCryptFreeObject(ハンドル)`。
///
/// # 契約
/// - 拒む: 鍵でなければ [`sake_cng_core::storage::StorageProviders::free`] の拒むもの
/// - 後: 鍵は放して SUCCESS、放した鍵は INVALID_HANDLE、他は提供者を放す @test(sake::guests ncrypt::the_default_host_matches_windows) @test(sake::guests ncryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn free_object(view: View<'_>, (ObjectHandle(handle),): (ObjectHandle,)) -> Result<Answer, Halt> {
    let state = view.state;
    if state.keys.free(handle) {
        return Ok(Answer::new(SUCCESS));
    }
    if state.keys.released(handle) {
        return Ok(Answer::new(INVALID_HANDLE));
    }
    let status = state.providers.free(handle).ok_or_else(|| refused(NcryptCase::UnknownHandle))?;
    Ok(Answer::new(status))
}

/// `NCryptDeleteKey(鍵, 旗)`。
///
/// # 契約
/// - 後: [`sake_cng_core::ncrypt::NcryptKeys::delete`] @test(sake::guests ncryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 無い。
pub fn delete_key(view: View<'_>, (ObjectHandle(handle), Flags(flags)): (ObjectHandle, Flags)) -> Result<Answer, Halt> {
    Ok(Answer::new(view.state.keys.delete(Flagged { handle, flags })))
}

/// `NCryptIsKeyHandle(ハンドル)`。
///
/// # 契約
/// - 後: 放していない鍵なら 1、他は 0 @test(sake::guests ncrypt::the_default_host_matches_windows) @test(sake::guests ncryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 無い。
pub fn is_key_handle(view: View<'_>, (ObjectHandle(handle),): (ObjectHandle,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(view.state.keys.holds(handle))))
}

/// `NCryptIsAlgSupported(提供者, アルゴリズム, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない NULL でない提供者、読めない名前は `Refused`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の名前は NULL_REF、他は [`storage::supported_status`] @test(sake::guests ncrypt::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn is_alg_supported(mut view: View<'_>, (ObjectHandle(provider), name, Flags(flags)): (ObjectHandle, Va, Flags)) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnreadableName);
    if let Some(answer) = refused_provider(state, provider)? {
        return Ok(answer);
    }
    let Some(name) = cng.name_at(name)? else { return Ok(Answer::new(NULL_REF)) };
    Ok(Answer::new(storage::supported_status(&name, flags)))
}
