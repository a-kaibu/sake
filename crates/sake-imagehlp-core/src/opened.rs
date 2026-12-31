//! 像の関数が受け取る、ゲストの開いたファイルのハンドル。

use sake_kernel32_core::handles::{FileKey, Object};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::rework::Reworking;
use sake_winfiles::whole::Unread;

use crate::cases::ImagehlpCase;

/// ERROR_INVALID_PARAMETER で FALSE の答え。
pub(crate) const INVALID: Answer = Answer::fail(WinError::INVALID_PARAMETER, 0);

/// 扱わない使い方 `case` で止まる。
pub(crate) fn refused(case: ImagehlpCase) -> Halt {
    Halt::Refused(case.into())
}

/// 関数がファイルにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// 読むだけ。
    Reads,
    /// 読んでから書き直す。
    Rewrites,
}

/// ハンドル `handle` の、`purpose` に使えるファイル。ファイルでないもの、向きの合わないもの、空のファイルは `None` (ERROR_INVALID_PARAMETER)。
///
/// # Errors
///
/// 読み書き中か FILE_FLAG_OVERLAPPED のファイルと、4 GiB を超えるファイル。
pub(crate) fn opened(state: &mut dyn Reworking, handle: Handle, purpose: Purpose) -> Result<Option<FileKey>, Halt> {
    let Some(Object::File(key)) = state.object(handle) else { return Ok(None) };
    let Some(open) = state.files().get(key) else { return Ok(None) };
    if !open.readable() || (purpose == Purpose::Rewrites && !open.writable()) {
        return Ok(None);
    }
    if open.busy() {
        return Err(refused(ImagehlpCase::ConcurrentCertificateFile));
    }
    if state.overlapped(key) {
        return Err(refused(ImagehlpCase::OverlappedCertificateFile));
    }
    match state.files().length(key) {
        // 空のファイルは像でない。
        None | Some(0) => Ok(None),
        Some(length) if u32::try_from(length).is_err() => Err(refused(ImagehlpCase::HugeCertificateFile)),
        Some(_) => Ok(Some(key)),
    }
}

/// ファイルへの頼みの答え `got`。要求を出せなければ ERROR_NO_SYSTEM_RESOURCES の答えを `Err` で返す。
///
/// # Errors
///
/// 読み書きの失敗と、読む間に変わったファイル。
pub(crate) fn settled(got: Result<Vec<u8>, Unread>) -> Result<Result<Vec<u8>, Answer>, Halt> {
    match got {
        Ok(bytes) => Ok(Ok(bytes)),
        Err(Unread::NoResources) => Ok(Err(Answer::fail(WinError::NO_SYSTEM_RESOURCES, 0))),
        Err(Unread::Missing | Unread::Empty | Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::Changed) => Err(refused(ImagehlpCase::CertificateIoFailed)),
    }
}
