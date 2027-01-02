//! ファイルの長さを今の位置にする (kernel32 の SetEndOfFile と、長さ 0 の `_lwrite`・`_hwrite`)。
//!
//! SetEndOfFile (Windows 実機 guest/setend.golden): 縮めるか、0 で伸ばす。位置は動かさず、成功しても最後のエラーは
//! 変えない。書けないハンドルは `ERROR_ACCESS_DENIED`、閉じたか無いハンドルは `ERROR_INVALID_HANDLE` で失敗する。

#[cfg(test)]
mod tests;

use sake_host::FoldedPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::mapping::span::{Cut, Truncation, cut};
use sake_kernel32_core::sync::EndKey;
use sake_core::end::Broken;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::relocating::rules::USER_MAPPED_FILE;
use crate::seek::Seeking;

/// `_lwrite`・`_hwrite` の失敗の値 (`HFILE_ERROR`)。
const HFILE_ERROR: u32 = u32::MAX;

/// 呼んだ関数の答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answering {
    /// 真偽 (SetEndOfFile)。
    Flag,
    /// 書いた数 (`_lwrite`・`_hwrite`)。
    Returned,
}

impl Answering {
    /// 最後のエラーを `error` にする失敗の答え。
    const fn refused(self, error: WinError) -> Answer {
        match self {
            Self::Flag => Answer::fail(error, 0),
            Self::Returned => Answer::fail(error, HFILE_ERROR),
        }
    }
}

/// ファイル `file` の長さを `len` にする要求。済めば土台が `answering` の形の成功 (0 バイトの転送) を呼び出し元へ返すので、
/// 処理は続きを持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Truncate {
    /// ゲストの開いたファイル。
    pub file: FileKey,
    /// 新しい長さ。
    pub len: u64,
    /// 答え方。
    pub answering: Answering,
}

impl Ask for Truncate {
    type Reply = core::convert::Infallible;
}

/// ファイルの長さを変える関数の触る所。
pub trait Truncating: Seeking {
    /// パイプの端に書けるか。
    ///
    /// # Errors
    /// 開いていない端。
    fn pipe_writable(&self, end: EndKey) -> Result<bool, Halt>;

    /// 道筋 `path` のファイルを裏にする写像のうち、最も大きいものの大きさ。
    fn mapped_size(&self, path: &FoldedPath) -> Option<u32>;
}

/// ハンドル `handle` のファイルの長さを、今の位置にする。無いハンドルは `ERROR_INVALID_HANDLE`、NUL は
/// `ERROR_INVALID_FUNCTION`、書けないハンドルは `ERROR_ACCESS_DENIED`、写像の残るファイルをその大きさより縮めるなら
/// `ERROR_USER_MAPPED_FILE`。
///
/// # Errors
/// 測っていないハンドル、同じファイルへの同時の同期の読み書き、写像より長い所まで縮めること。
pub fn truncate(state: &mut dyn Truncating, handle: Handle, answering: Answering) -> Result<Step<Truncate, ()>, Halt> {
    let refused = |error| Ok(Step::Done(answering.refused(error)));
    let Some(object) = state.object(handle) else { return refused(WinError::INVALID_HANDLE) };
    let case = match object {
        Object::File(file) => return truncate_file(state, file, answering),
        Object::Null => return refused(WinError::INVALID_FUNCTION),
        Object::Pipe(end) => return refused(pipe_refusal(state, end)?),
        Object::ConsoleOutput(_) => Kernel32Case::ResizeConsole,
        Object::Directory(_) => Kernel32Case::DirectoryHandle,
        Object::Key(..) | Object::Desktop | Object::Station => Kernel32Case::RegistryKeyHandle,
        Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_) => Kernel32Case::ResizeKernelObject,
    };
    Err(Halt::Refused(case.into()))
}

/// パイプの端の長さは変えられない。その理由。
fn pipe_refusal(state: &dyn Truncating, end: EndKey) -> Result<WinError, Halt> {
    if state.pipe_busy(end) {
        return Err(Halt::Refused(Kernel32Case::ConcurrentSyncReadWrite.into()));
    }
    if !state.pipe_writable(end)? {
        return Ok(WinError::ACCESS_DENIED);
    }
    let (_, held) = state.pipe_extent(end).ok_or(Halt::Broken(Broken::State("ハンドルの指すパイプの端が無い")))?;
    Ok(match held {
        Ok(_) => WinError::INVALID_PARAMETER,
        Err(error) => error,
    })
}

/// 開いたファイル `file` の長さを今の位置にする。
fn truncate_file(state: &mut dyn Truncating, file: FileKey, answering: Answering) -> Result<Step<Truncate, ()>, Halt> {
    let gone = Halt::Broken(Broken::State("ハンドルの指すファイルが無い"));
    let open = state.files().get(file).ok_or(gone)?;
    if !open.writable() {
        return Ok(Step::Done(answering.refused(WinError::ACCESS_DENIED)));
    }
    if open.busy() {
        return Err(Halt::Refused(Kernel32Case::ConcurrentSyncReadWrite.into()));
    }
    let (len, path) = (open.position(), open.path().clone());
    let size = state.files().length(file).ok_or(Halt::Broken(Broken::State("開いたファイルの長さが無い")))?;
    match cut(Truncation { held: state.mapped_size(&path), file: size, len }) {
        Cut::Free => Ok(Step::Ask(Truncate { file, len, answering }, ())),
        Cut::Refused => Ok(Step::Done(answering.refused(USER_MAPPED_FILE))),
        Cut::Unmeasured => Err(Halt::Refused(Kernel32Case::CutBehindMapping.into())),
    }
}

/// SetEndOfFile。
#[derive(Clone, Copy, Debug)]
pub struct SetEndOfFile;

impl Operation for SetEndOfFile {
    type State<'a> = &'a mut dyn Truncating;
    type Args = (Handle,);
    type Ask = Truncate;
    type Next = ();

    fn start(state: Self::State<'_>, (handle,): Self::Args) -> Result<Step<Truncate, ()>, Halt> {
        truncate(state, handle, Answering::Flag)
    }

    fn resume(_: Self::State<'_>, (): (), reply: core::convert::Infallible) -> Result<Step<Truncate, ()>, Halt> {
        match reply {}
    }
}
