//! ディレクトリの変化の通知 (kernel32 の `FindFirstChangeNotificationA`・`W`・`FindNextChangeNotification`・
//! `FindCloseChangeNotification`)。見張る表と、合図の後の変化の溜め方は [`crate::watches`]。
//!
//! どの操作がどの種類の変化を何回起こすかは Windows 実機 (guest/chgkinds.golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::{Kernel, ProcessId, SignalMode, SignalOp, SignalSpec};
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::handles::{ChangeWatch, Handles, Object};
use sake_winapi::args::{Bool32, Flags, Handle};
use sake_winapi::error::{INVALID_HANDLE_VALUE, WinError};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::path::reading::read_path;
use crate::volume::{Kind, Volumes};
use crate::watches::{Asked, Kinds, Raised, Watches};

/// 変化の通知の関数の触る所。
pub trait Watching: Volumes {
    /// 通知の表。
    fn watches(&mut self) -> &mut Watches;

    /// 呼んだプロセスのハンドルの表。
    fn handles(&mut self) -> &mut Handles;

    /// kome と、呼んだプロセス。
    fn kernel(&mut self) -> (&mut Kernel, ProcessId);
}

/// 通知のフィルタの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    /// 測った種類の組。
    Kinds(Kinds),
    /// 空か、知らないビット (ERROR_INVALID_PARAMETER)。
    Invalid,
    /// 触れた時刻・作った時刻・セキュリティの変化を含む組 (同じ操作でも実行のたびに変わるか、測っていない)。
    Unmeasured,
}

/// 触れた時刻 (0x20)・作った時刻 (0x40)・セキュリティ (0x100) の変化。
const UNMEASURED: u32 = 0x160;

/// 名前が増えるか消える変化の種類。
///
/// # 契約
/// - 後: ファイルなら FILE_NAME、ディレクトリなら DIR_NAME @kani(change_filter)
#[must_use]
pub const fn name_kind(kind: Kind) -> Kinds {
    match kind {
        Kind::File => Kinds::FILE_NAME,
        Kind::Directory => Kinds::DIR_NAME,
    }
}

/// FindFirstChangeNotification のフィルタを読む。
///
/// # 契約
/// - 後: 空か、FILE_NOTIFY_CHANGE_* でないビットがあれば `Invalid`、[`UNMEASURED`] があれば `Unmeasured`、他はその種類の組 @kani(change_filter) @test(sake::guests chgnotif::the_default_host_matches_windows)
const fn filter_of(bits: u32) -> Filter {
    let measured = bits & !UNMEASURED;
    match Kinds::of_filter(measured) {
        Some(kinds) if bits & UNMEASURED == 0 => Filter::Kinds(kinds),
        Some(_) => Filter::Unmeasured,
        None if bits != 0 && measured == 0 => Filter::Unmeasured,
        None => Filter::Invalid,
    }
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 通知を作る。
fn find_first(state: &mut dyn Watching, chars: Encoding, (name, subtree, filter): (Va, Bool32, Flags)) -> Result<Answer, Halt> {
    let (path, ending) = match read_path(state, name, chars)? {
        Ok(read) => read,
        Err(error) => return Ok(Answer::fail(error, INVALID_HANDLE_VALUE)),
    };
    let filter = match filter_of(filter.0) {
        Filter::Kinds(kinds) => kinds,
        Filter::Invalid => return Ok(Answer::fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE)),
        Filter::Unmeasured => return Err(refused(Kernel32Case::ChangeFilterUnmeasured)),
    };
    if !path.parts().is_empty() {
        match state.kind_of(&path, ending)? {
            Ok(Kind::Directory) => {}
            Ok(Kind::File) | Err(WinError::DIRECTORY) => return Ok(Answer::fail(WinError::DIRECTORY, INVALID_HANDLE_VALUE)),
            Err(WinError::FILE_NOT_FOUND) => return Ok(Answer::fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE)),
            Err(_) => return Err(refused(Kernel32Case::ChangeUnderMissingDirectory)),
        }
    }
    let (kernel, process) = state.kernel();
    let signal = match kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)) {
        Ok(signal) => signal,
        Err(kome::Error::Exhausted(_)) => return Ok(Answer::fail(WinError::NO_SYSTEM_RESOURCES, INVALID_HANDLE_VALUE)),
        Err(error) => return Err(error.into()),
    };
    let key = state.watches().insert(path.folded(), subtree.0 != 0, filter, Raised { owner: process, signal });
    let watch = ChangeWatch { key, signal };
    let Some(handle) = state.handles().insert(Object::Change(watch)) else {
        release(state, watch)?;
        return Err(Halt::Exhausted(kome::Resource::HostMemory));
    };
    Ok(Answer::new(handle.0))
}

/// `FindFirstChangeNotificationA(ディレクトリ, 下も見るか, フィルタ)`。
///
/// # 契約
/// - 後: 通知のハンドル。名前の誤り・フィルタの誤り・ディレクトリでない道筋は最後のエラーと INVALID_HANDLE_VALUE @test(a_watch_is_made_asked_and_closed) @test(sake::guests chgnotif::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方、読めない名前、記憶域と kome の失敗。
pub fn find_first_change_notification_a(state: &mut dyn Watching, args: (Va, Bool32, Flags)) -> Result<Answer, Halt> {
    find_first(state, Encoding::Ansi, args)
}

/// `FindFirstChangeNotificationW(ディレクトリ, 下も見るか, フィルタ)`。
///
/// # 契約
/// - 後: [`find_first_change_notification_a`] と同じで、名前は UTF-16 @test(a_watch_is_made_asked_and_closed)
///
/// # Errors
/// [`find_first_change_notification_a`] と同じ。
pub fn find_first_change_notification_w(state: &mut dyn Watching, args: (Va, Bool32, Flags)) -> Result<Answer, Halt> {
    find_first(state, Encoding::Wide, args)
}

/// ハンドル `handle` の指す通知。INVALID_HANDLE_VALUE か開いていないハンドルは `None`。
fn watch_of(state: &mut dyn Watching, handle: Handle) -> Result<Option<ChangeWatch>, Halt> {
    if handle.0 == INVALID_HANDLE_VALUE {
        return Ok(None);
    }
    if handle.0 == 0xFFFF_FFFE {
        return Err(refused(Kernel32Case::PseudoHandle));
    }
    match state.handles().get(handle) {
        Some(Object::Change(watch)) => Ok(Some(watch)),
        None => Ok(None),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Key(..) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Port(_) | Object::Desktop | Object::Station | Object::Shared(_)) => {
            Err(refused(Kernel32Case::OtherHandleAsChange))
        }
    }
}

/// `FindNextChangeNotification(hChangeHandle)`: 次の変化を待つ。溜まった変化があれば合図のまま TRUE。
///
/// # 契約
/// - 後: 上の通り。見張るディレクトリが消えていれば合図を消して ERROR_ACCESS_DENIED @test(a_watch_is_made_asked_and_closed)
///
/// # Errors
/// 扱わないハンドルと kome の失敗。
pub fn find_next_change_notification(state: &mut dyn Watching, (handle,): (Handle,)) -> Result<Answer, Halt> {
    let Some(watch) = watch_of(state, handle)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    let asked = state.watches().ask(watch.key).ok_or(Halt::Broken(sake_core::end::Broken::State("ハンドルのある通知が表に無い")))?;
    if asked == Asked::Ready {
        return Ok(Answer::new(TRUE));
    }
    let (kernel, process) = state.kernel();
    kernel.signal(process, watch.signal, SignalOp::Set(0))?;
    Ok(if asked == Asked::Gone { Answer::fail(WinError::ACCESS_DENIED, FALSE) } else { Answer::new(TRUE) })
}

/// 通知 `watch` を消し、合図を放す。
///
/// # 契約
/// - 後: 表に無く、合図の参照が一つ減る @test(a_watch_is_made_asked_and_closed)
///
/// # Errors
/// kome の失敗。
pub fn release(state: &mut dyn Watching, watch: ChangeWatch) -> Result<(), Halt> {
    state.watches().remove(watch.key);
    let (kernel, process) = state.kernel();
    kernel.release_object(process, watch.signal)?;
    Ok(())
}

/// `FindCloseChangeNotification(hChangeHandle)`。INVALID_HANDLE_VALUE は何もせず TRUE。
///
/// # 契約
/// - 後: ハンドルを閉じて通知を消す。開いていないハンドルは ERROR_INVALID_HANDLE @test(a_watch_is_made_asked_and_closed)
///
/// # Errors
/// 扱わないハンドルと kome の失敗。
pub fn find_close_change_notification(state: &mut dyn Watching, (handle,): (Handle,)) -> Result<Answer, Halt> {
    if handle.0 == INVALID_HANDLE_VALUE {
        return Ok(Answer::new(TRUE));
    }
    let Some(watch) = watch_of(state, handle)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    state.handles().remove(handle);
    release(state, watch)?;
    Ok(Answer::new(TRUE))
}
