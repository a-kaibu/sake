//! ファイルと名前付きパイプの端を完了ポートに結ぶ関数 (kernel32 の `CreateIoCompletionPort`) と、終わりの知らせを消す
//! 関数 (`SetFileCompletionNotificationModes`)。

#[cfg(test)]
mod tests;

use kome::{ObjectId, ProcessId};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::step::{Answer, Halt};

use super::{Binding, PortKey};
use crate::cases::Kernel32Case;
use crate::error::{INVALID_HANDLE_VALUE, WinError};
use crate::handles::{EndKey, FileKey, Object};
use crate::pipe::table::types::{Open, Quiet};
use crate::thread::affinity::PROCESSORS;
use crate::word::{FALSE, TRUE};

/// FILE_SKIP_COMPLETION_PORT_ON_SUCCESS。
const SKIP_PORT: u32 = 1;
/// FILE_SKIP_SET_EVENT_ON_HANDLE。
const SKIP_HANDLE: u32 = 2;

/// FILE_FLAG_OVERLAPPED で開いたファイル。
#[derive(Clone, Copy, Debug, Save)]
pub struct AsyncFile {
    /// ファイルのハンドルを待つ合図 (開いた時は立っている)。
    pub signal: ObjectId,
    /// 結んだ完了ポート。
    pub port: Option<Binding>,
    /// 終わりを知らせない所。
    pub quiet: Quiet,
}

/// 結ぶ関数の触る所。
pub trait Attaching {
    /// ハンドルの指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 呼んだプロセス。
    fn process(&self) -> ProcessId;

    /// FILE_FLAG_OVERLAPPED で開いたファイル `file`。
    fn async_file(&mut self, file: FileKey) -> Option<&mut AsyncFile>;

    /// 名前付きパイプの端 `end`。
    fn pipe_end(&mut self, end: EndKey) -> Option<&mut Open>;

    /// 同時に動かす数が `limit` の空のポートと、そのハンドルを作る。
    ///
    /// # Errors
    ///
    /// 合図かハンドルが尽きること。
    fn new_port(&mut self, limit: u32) -> Result<(Handle, PortKey), Halt>;
}

/// 重なった入出力の関数に渡せるハンドルの指すもの `object` のファイル。ファイルでないものと無いハンドルは `None`。
///
/// # Errors
/// コンソール、レジストリの鍵、ソケットは扱わない。
pub const fn file_of(object: Option<Object>) -> Result<Option<FileKey>, Kernel32Case> {
    match object {
        Some(Object::File(key)) => Ok(Some(key)),
        Some(Object::ConsoleOutput(_)) => Err(Kernel32Case::OverlappedConsole),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(_) | None => Ok(None),
    }
}

/// 知らせを消す旗 `flags` を足した [`Quiet`]。知らないビットがあるか、FILE_FLAG_OVERLAPPED でないもの (`before` が
/// `None`) に 0 でない旗なら `None`。前に消したものは残る。
#[must_use]
pub const fn quieter(before: Option<Quiet>, flags: u32) -> Option<Quiet> {
    if flags & !(SKIP_PORT | SKIP_HANDLE) != 0 {
        return None;
    }
    match before {
        Some(before) => Some(Quiet { port: before.port || flags & SKIP_PORT != 0, handle: before.handle || flags & SKIP_HANDLE != 0 }),
        None if flags == 0 => Some(Quiet { port: false, handle: false }),
        None => None,
    }
}

/// 作る時に渡した上限 `threads` の、同時に動かす数。0 ならゲストに見せる CPU の数。
pub(super) const fn limit_of(threads: u32) -> u32 {
    if threads == 0 { PROCESSORS.count_ones() } else { threads }
}

/// ポートに結ぶもの。
#[derive(Clone, Copy)]
enum Bindee {
    File(FileKey),
    Pipe(EndKey),
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

const fn missing(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// ポートに結べるか。FILE_FLAG_OVERLAPPED でないか、もう (閉じたポートにでも) 結んであれば偽。
fn bindable(state: &mut dyn Attaching, bound: Bindee) -> Result<bool, Halt> {
    match bound {
        Bindee::File(file) => Ok(state.async_file(file).is_some_and(|file| file.port.is_none())),
        Bindee::Pipe(end) => {
            let process = state.process();
            let open = state.pipe_end(end).ok_or_else(|| missing("結ぶハンドルの指すパイプの端が無い"))?;
            let Some(lamp) = open.lamp.filter(|lamp| lamp.overlapped) else { return Ok(false) };
            if lamp.process != process {
                return Err(refused(Kernel32Case::OtherProcessPort));
            }
            Ok(open.bound.is_none())
        }
    }
}

/// `CreateIoCompletionPort(ファイル, ポート, 値, 上限)`。
///
/// ファイルが INVALID_HANDLE_VALUE なら新しいポート (ポートを渡せば
/// ERROR_INVALID_PARAMETER)。他はファイルでないものを ERROR_INVALID_HANDLE、FILE_FLAG_OVERLAPPED でないか、もう結んだ
/// ファイルを ERROR_INVALID_PARAMETER、ポートでないものを ERROR_INVALID_HANDLE で 0 とし、ファイルを渡したポートか新しい
/// ポートに結んでそのハンドルを返す。成功しても最後のエラーは変えない。ファイルを確かめてからポートを確かめる。
///
/// # Errors
/// [`file_of`] の拒むもの、他のプロセスの作ったパイプの端、合図かハンドルが尽きること。
pub fn create_io_completion_port(state: &mut dyn Attaching, (file, port, key, threads): (Handle, Handle, Number, Number)) -> Result<Answer, Halt> {
    if file.0 == INVALID_HANDLE_VALUE {
        if port.0 != 0 {
            return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
        }
        let (handle, _) = state.new_port(limit_of(threads.0))?;
        return Ok(Answer::new(handle.0));
    }
    let bound = match state.object(file) {
        Some(Object::Pipe(end)) => Bindee::Pipe(end),
        object => match file_of(object).map_err(refused)? {
            Some(key) => Bindee::File(key),
            None => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        },
    };
    if !bindable(state, bound)? {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let (handle, port) = if port.0 == 0 {
        state.new_port(limit_of(threads.0))?
    } else {
        let Some(Object::Port(known)) = state.object(port) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) };
        (port, known)
    };
    let binding = Binding { port, key: key.0 };
    match bound {
        Bindee::File(file) => {
            if let Some(file) = state.async_file(file) {
                file.port = Some(binding);
            }
        }
        Bindee::Pipe(end) => {
            if let Some(open) = state.pipe_end(end) {
                open.bound = Some(binding);
            }
        }
    }
    Ok(Answer::new(handle.0))
}

/// `SetFileCompletionNotificationModes(ファイル, 旗)`。旗は 8 ビット。
///
/// ファイルでもパイプの端でもなければ
/// ERROR_INVALID_HANDLE、[`quieter`] の拒む旗は ERROR_INVALID_PARAMETER で FALSE。他は知らせを消して最後のエラーを
/// 変えずに TRUE。
///
/// # Errors
/// [`file_of`] の拒むもの。
pub fn set_file_completion_notification_modes(state: &mut dyn Attaching, (handle, flags): (Handle, Flags)) -> Result<Answer, Halt> {
    let flags = flags.0 & 0xFF;
    let invalid = Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    let object = state.object(handle);
    if let Some(Object::Pipe(end)) = object {
        let open = state.pipe_end(end).ok_or_else(|| missing("旗を変える端が無い"))?;
        let known = open.lamp.filter(|lamp| lamp.overlapped).map(|_| open.quiet);
        let Some(quiet) = quieter(known, flags) else { return invalid };
        open.quiet = quiet;
        return Ok(Answer::new(TRUE));
    }
    let Some(file) = file_of(object).map_err(refused)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    let opened = state.async_file(file);
    let Some(quiet) = quieter(opened.as_ref().map(|file| file.quiet), flags) else { return invalid };
    if let Some(file) = opened {
        file.quiet = quiet;
    }
    Ok(Answer::new(TRUE))
}
