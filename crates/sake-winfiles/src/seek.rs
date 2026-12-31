//! ファイルの位置と長さ (kernel32 の `SetFilePointer`・`SetFilePointerEx`・`GetFileSize`・`GetFileSizeEx`・`GetFileType`)。
//!
//! 位置は開いたファイルごと、長さは同じファイルを開いた全てのハンドルで共有する ([`Files`])。終わりより先へ動かしてもよく、
//! 書けばそこまで長さが伸びる (guest/seek.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::seek::{Halves, join, moved, split};
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::sync::EndKey;
use sake_winapi::args::{Handle, Offset, SeekOrigin};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};

use crate::files::Files;

/// `SetFilePointer` と `GetFileSize` の失敗の値 (INVALID_SET_FILE_POINTER・INVALID_FILE_SIZE)。
const INVALID: u32 = 0xFFFF_FFFF;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 動かし方。
const FILE_BEGIN: u32 = 0;
const FILE_CURRENT: u32 = 1;
const FILE_END: u32 = 2;

/// `GetFileType` の値。
const FILE_TYPE_UNKNOWN: u32 = 0;
const FILE_TYPE_DISK: u32 = 1;
const FILE_TYPE_CHAR: u32 = 2;
const FILE_TYPE_PIPE: u32 = 3;

/// 位置と長さの関数の触る所。
pub trait Seeking {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// ハンドルの指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 開いているファイル。
    fn files(&mut self) -> &mut Files;

    /// パイプの端が、同期の読み書きの最中か。
    fn pipe_busy(&self, end: EndKey) -> bool;

    /// パイプの端の位置と、長さに見える数。開いていなければ `None`。
    fn pipe_extent(&self, end: EndKey) -> Option<(u64, Result<u64, WinError>)>;

    /// パイプの端の位置を変える。
    fn pipe_seek(&mut self, end: EndKey, position: u64);

    /// 長さを尋ねたパイプの端の合図をシグナルにする。
    ///
    /// # Errors
    /// 合図を送れない。
    fn pipe_sized(&mut self, end: EndKey) -> Result<(), Halt>;

    /// NUL の装置の覚える位置。
    fn null_position(&mut self) -> &mut u64;
}

/// 位置と長さを扱えるハンドルの指すもの。扱えなければ、ゲストへ返す失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// ファイル。
    File(FileKey),
    /// パイプの端 (位置は覚えるだけで、読み書きは見ない)。
    Pipe(EndKey),
    /// NUL の装置 (同じく覚えるだけで、長さは 0)。
    Null,
    /// 扱えないハンドル。
    Fail(WinError),
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// ハンドルの指すもの。
///
/// ファイルなら `Target::File`、パイプの端なら `Target::Pipe`、NUL なら `Target::Null`、イベント・スレッド・mutex・無効な
/// ハンドルなら `Target::Fail(ERROR_INVALID_HANDLE)`。
///
/// # Errors
/// 表に無いファイルのハンドル、コンソール・ディレクトリ・レジストリ・ソケットのハンドル、読み書きの途中のファイル。
pub fn target(state: &mut dyn Seeking, handle: Handle) -> Result<Target, Halt> {
    match state.object(handle) {
        Some(Object::File(key)) => {
            let open = state.files().get(key).ok_or(broken("ハンドルの指すファイルが無い"))?;
            if open.busy() {
                return Err(refused(Kernel32Case::ConcurrentSyncReadWrite));
            }
            Ok(Target::File(key))
        }
        Some(Object::Pipe(end)) => {
            if state.pipe_busy(end) {
                return Err(refused(Kernel32Case::ConcurrentSyncReadWrite));
            }
            Ok(Target::Pipe(end))
        }
        Some(Object::Null) => Ok(Target::Null),
        Some(Object::Directory(_)) => Err(refused(Kernel32Case::DirectoryHandle)),
        Some(Object::ConsoleOutput(_)) => Err(refused(Kernel32Case::ConsoleHandle)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(refused(Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => Err(refused(Kernel32Case::SocketHandle)),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(Target::Fail(WinError::INVALID_HANDLE)),
    }
}

/// 相手の今の位置と長さ。扱えないハンドルはその最後のエラー、長さだけが分からない端は長さがその最後のエラー。
fn extent(state: &mut dyn Seeking, target: Target) -> Result<Result<(u64, Result<u64, WinError>), WinError>, Halt> {
    Ok(Ok(match target {
        Target::File(key) => {
            let files = state.files();
            let position = files.get(key).ok_or(broken("ハンドルの指すファイルが無い"))?.position();
            (position, Ok(files.length(key).ok_or(broken("ファイルの長さが無い"))?))
        }
        Target::Pipe(end) => state.pipe_extent(end).ok_or(broken("ハンドルの指すパイプが無い"))?,
        Target::Null => (*state.null_position(), Ok(0)),
        Target::Fail(error) => return Ok(Err(error)),
    }))
}

/// 相手の位置を `position` にする。
fn go(state: &mut dyn Seeking, target: Target, position: u64) {
    match target {
        Target::File(key) => state.files().seek(key, position),
        Target::Pipe(end) => state.pipe_seek(end, position),
        Target::Null => *state.null_position() = position,
        Target::Fail(_) => {}
    }
}

/// 相手の `method` の始まりから `distance` 動いた位置 (まだ動かさない)。扱えないハンドルはその最後のエラー、他の始まりは
/// ERROR_INVALID_PARAMETER、0 より前と符号つきの 64 ビットの外は ERROR_NEGATIVE_SEEK。
fn reach(state: &mut dyn Seeking, target: Target, distance: i64, method: SeekOrigin) -> Result<Result<u64, WinError>, Halt> {
    let (position, length) = match extent(state, target)? {
        Ok(extent) => extent,
        Err(error) => return Ok(Err(error)),
    };
    let origin = match method.0 {
        FILE_BEGIN => 0,
        FILE_CURRENT => position,
        FILE_END => match length {
            Ok(length) => length,
            Err(error) => return Ok(Err(error)),
        },
        _ => return Ok(Err(WinError::INVALID_PARAMETER)),
    };
    Ok(moved(origin, distance).ok_or(WinError::NEGATIVE_SEEK))
}

/// `SetFilePointer` (と上の半分の指し先の無い `_llseek`)。新しい位置の下の半分を返す。最後のエラーは、下の半分が
/// INVALID_SET_FILE_POINTER と同じ値のときだけ 0 にし、他は変えない。上の半分の指し先が無ければ下の半分を符号つきの
/// 32 ビットとして読み、新しい位置が 4 GiB 以上なら位置を動かさず ERROR_INVALID_PARAMETER。
///
/// # Errors
/// [`target`] の拒むハンドル、指し先の読み書きの失敗。
pub fn set_file_pointer(state: &mut dyn Seeking, (handle, low, high_at, method): (Handle, Offset, Va, SeekOrigin)) -> Result<Answer, Halt> {
    let target = target(state, handle)?;
    if let Target::Fail(error) = target {
        return Ok(Answer::fail(error, INVALID));
    }
    let distance = if high_at.get() == 0 {
        i64::from(i32::from_ne_bytes(low.0.to_ne_bytes()))
    } else {
        let [high] = state.guest().words::<1>(high_at)?;
        i64::from_ne_bytes(join(Halves { low: low.0, high }).to_ne_bytes())
    };
    let position = match reach(state, target, distance, method)? {
        Ok(position) => position,
        Err(error) => return Ok(Answer::fail(error, INVALID)),
    };
    let (new_low, new_high) = split(position);
    if high_at.get() == 0 && new_high != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, INVALID));
    }
    go(state, target, position);
    if high_at.get() != 0 {
        state.guest().write(high_at, &new_high.to_le_bytes())?;
    }
    // 成功は最後のエラーを変えない (guest/seek.golden の error の行)。ただし下の半分が INVALID_SET_FILE_POINTER と同じ値なら、
    // 失敗と見分けられるよう 0 にする (high.negative.error)。
    if new_low == INVALID { Ok(Answer::fail(WinError::SUCCESS, new_low)) } else { Ok(Answer::new(new_low)) }
}

/// `SetFilePointerEx`。指し先があれば新しい位置を 64 ビットで書いて TRUE (最後のエラーは変えない)。
///
/// # Errors
/// [`target`] の拒むハンドル、指し先の書き込みの失敗。
pub fn set_file_pointer_ex(state: &mut dyn Seeking, (handle, distance, out, method): (Handle, LargeInteger, Va, SeekOrigin)) -> Result<Answer, Halt> {
    let target = target(state, handle)?;
    let position = match reach(state, target, i64::from_ne_bytes(distance.0.to_ne_bytes()), method)? {
        Ok(position) => position,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    go(state, target, position);
    if out.get() != 0 {
        state.guest().write(out, &position.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}

/// ファイルの長さ。扱えないハンドルはゲストへの失敗。パイプの端は合図がシグナルになる。
fn length(state: &mut dyn Seeking, handle: Handle) -> Result<Result<u64, WinError>, Halt> {
    let target = target(state, handle)?;
    if let Target::Pipe(end) = target {
        state.pipe_sized(end)?;
    }
    Ok(extent(state, target)?.and_then(|(_, length)| length))
}

/// `GetFileSize`。長さの下の半分を返し、指し先があれば上の半分を書く (最後のエラーは変えない)。
///
/// # Errors
/// [`target`] の拒むハンドル、指し先の書き込みの失敗。
pub fn get_file_size(state: &mut dyn Seeking, (handle, high_at): (Handle, Va)) -> Result<Answer, Halt> {
    let len = match length(state, handle)? {
        Ok(len) => len,
        Err(error) => return Ok(Answer::fail(error, INVALID)),
    };
    let (low, high) = split(len);
    if high_at.get() != 0 {
        state.guest().write(high_at, &high.to_le_bytes())?;
    }
    // 成功は最後のエラーを変えない (guest/seek.golden の size.error)。
    Ok(Answer::new(low))
}

/// `GetFileSizeEx`。長さを 64 ビットで書いて TRUE (最後のエラーは変えない)。
///
/// # Errors
/// [`target`] の拒むハンドル、指し先の書き込みの失敗。
pub fn get_file_size_ex(state: &mut dyn Seeking, (handle, size_at): (Handle, Va)) -> Result<Answer, Halt> {
    let len = match length(state, handle)? {
        Ok(len) => len,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    state.guest().write(size_at, &len.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `GetFileType`。
///
/// # Errors
/// [`file_type`] の拒むもの。
pub fn get_file_type(state: &mut dyn Seeking, (handle,): (Handle,)) -> Result<Answer, Halt> {
    match file_type(state.object(handle)).map_err(refused)? {
        Some(kind) => Ok(Answer::new(kind)),
        None => Ok(Answer::fail(WinError::INVALID_HANDLE, FILE_TYPE_UNKNOWN)),
    }
}

/// ハンドルの指すもの `object` のファイルの種類。
///
/// 標準出力と標準エラーはホストが受け取る流れで、端末ではない (Windows で出力を別のプロセスかファイルへ渡したときと同じく、
/// C のランタイムは緩衝して書く。guest/stdio.golden の stdout の行)。
///
/// # 契約
/// - 拒む: 他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: ファイルは FILE_TYPE_DISK、NUL は FILE_TYPE_CHAR、パイプの端と標準出力と標準エラーは FILE_TYPE_PIPE。他のものと無いハンドルは `None` @kani(file_types) @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests stdinpipe::the_default_host_matches_windows)
///
/// # Errors
/// レジストリのキー・デスクトップ・ウィンドウステーション・ソケット。
#[flux_rs::sig(fn(Option<Object>) -> Result<Option<u32{v: v <= 3}>, Kernel32Case>)]
pub const fn file_type(object: Option<Object>) -> Result<Option<u32>, Kernel32Case> {
    match object {
        Some(Object::File(_) | Object::Directory(_)) => Ok(Some(FILE_TYPE_DISK)),
        Some(Object::Null) => Ok(Some(FILE_TYPE_CHAR)),
        Some(Object::Pipe(_) | Object::ConsoleOutput(_)) => Ok(Some(FILE_TYPE_PIPE)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(None),
    }
}
