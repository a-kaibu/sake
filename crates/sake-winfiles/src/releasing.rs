//! CloseHandle: ハンドルを表から消し、指すものを種類ごとに放す。

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

use sake_host::FoldedPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::handles::{FileKey, Handles, Object};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::files::OpenFile;
use crate::locking::{Locking, freed};

/// 現在のプロセスの疑似ハンドル。
pub(crate) const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
/// 呼んだスレッドの疑似ハンドル。
pub(crate) const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

/// ハンドルを閉じる処理の触る所。
pub trait Releasing: Locking {
    /// ハンドルの表。
    fn handles(&mut self) -> &mut Handles;

    /// ファイル `key` のハンドルを一つ閉じて、書いた変化を知らせる。消すと決まって消した道筋があれば返す。
    ///
    /// # Errors
    ///
    /// 知らせを送れない。
    fn close_file(&mut self, key: FileKey) -> Result<Option<FoldedPath>, Halt>;

    /// 閉じて消えたファイル `path` を、名前の変化として扱う。
    ///
    /// # Errors
    ///
    /// 知らせを送れない。
    fn removed(&mut self, path: &FoldedPath) -> Result<(), Halt>;

    /// 閉じきった FILE_FLAG_OVERLAPPED のファイル `key` の合図を放す。
    ///
    /// # Errors
    ///
    /// 合図を放せない。
    fn forget_async(&mut self, key: FileKey) -> Result<(), Halt>;

    /// ファイルでない `object` の、閉じたハンドルの分を放す。
    ///
    /// # Errors
    ///
    /// 放せない。
    fn release_object(&mut self, object: Object) -> Result<(), Halt>;
}

/// 現在のプロセスか現在のスレッドの疑似ハンドル (CloseHandle は何もせずに TRUE)。
///
/// # 契約
/// - 後: 0xFFFFFFFF と 0xFFFFFFFE だけが真 (guest/sysmisc.golden の close.current_process・close.current_thread) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(close_pseudo_handles)
const fn current_pseudo(handle: u32) -> bool {
    handle == CURRENT_PROCESS || handle == CURRENT_THREAD
}

/// `CloseHandle(ハンドル)`。疑似ハンドルは何もせずに TRUE で、最後のエラーは変えない
/// (guest/sysmisc.golden の close.current_process・close.current_thread)。無いハンドルなら ERROR_INVALID_HANDLE で FALSE。
///
/// # Errors
///
/// [`close`] の拒むもの。
pub fn close_handle(state: &mut dyn Releasing, (handle,): (Handle,)) -> Result<Answer, Halt> {
    if current_pseudo(handle.0) {
        return Ok(Answer::new(1));
    }
    let Some(object) = state.handles().get(handle) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) };
    close(state, handle, object)?;
    Ok(Answer::new(1))
}

/// 閉じた後の扱いを測っていないハンドルなら止める。
fn closable(state: &mut dyn Releasing, object: Object) -> Result<(), Halt> {
    let case = match object {
        Object::Key(..) | Object::Desktop | Object::Station => Some(Kernel32Case::RegistryKeyHandle),
        Object::File(key) if state.lock_waits().waits_on(key) => Some(Kernel32Case::CloseWaitedLock),
        Object::File(key) if state.files().vanishes_busy(key) => Some(Kernel32Case::CloseVanishingBusy),
        Object::Pipe(end) if state.pipe_busy(end) => Some(Kernel32Case::CloseWaitedPipe),
        Object::Null
        | Object::ConsoleOutput(_)
        | Object::Pipe(_)
        | Object::File(_)
        | Object::Event(_)
        | Object::Thread(_)
        | Object::Mutex(_)
        | Object::Semaphore(_)
        | Object::Process(_)
        | Object::Timer(_)
        | Object::Change(_)
        | Object::ChildProcess(_)
        | Object::ChildThread(_)
        | Object::Token(..)
        | Object::Section(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Snapshot(_)
        | Object::Directory(_)
        | Object::Shared(_) => None,
    };
    match case {
        Some(case) => Err(Halt::Refused(case.into())),
        None => Ok(()),
    }
}

/// 開いているハンドル `handle` を表から消してから、指すもの `object` を放す。ファイルは外れた錠を待つスレッドに掛ける。
///
/// # Errors
///
/// レジストリのキー・デスクトップ・ウィンドウステーションのハンドルと、錠やパイプを待つスレッドがいるファイル
/// (閉じた後の待ちを Windows で測っていない) は止まる。放す途中の失敗。
pub fn close(state: &mut dyn Releasing, handle: Handle, object: Object) -> Result<(), Halt> {
    closable(state, object)?;
    state.handles().remove(handle);
    let Object::File(key) = object else { return state.release_object(object) };
    if let Some(path) = state.close_file(key)? {
        state.removed(&path)?;
    }
    // 閉じたハンドルの錠は外れる。
    freed(state)?;
    if !state.files().get(key).is_some_and(OpenFile::held) {
        state.forget_async(key)?;
    }
    Ok(())
}
