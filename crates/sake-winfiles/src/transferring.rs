//! 同期の読み書き (ReadFile・WriteFile・`_lread`・`_lwrite`・`NtReadFile`・`NtWriteFile`) を始める前の判断。
//!
//! ハンドルを確かめ、バッファと他のハンドルの錠を確かめる順番は、読み出しはバッファが先、書き込みは錠が先
//! (guest/filelock.golden の nobuffer)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::Span as Range;
use sake_host::Stream;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::sync::EndKey;
use sake_num::host_len;
use sake_winapi::args::Handle;
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::files::{Span, Usage};
use crate::rework::Reworking;

/// 同期の読み書きの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 読み書きするハンドル。
    pub handle: Handle,
    /// ゲストのバッファ。
    pub buffer: Va,
    /// 読み書きするバイト数。
    pub len: u32,
}

/// 読み書きできるハンドルの指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    /// ファイル。
    File(FileKey),
    /// 標準出力か標準エラー。
    Stream(Stream),
    /// パイプの端。
    Pipe(EndKey),
    /// NUL の装置。
    Null,
}

/// ハンドルの指すもの `object` の、読む (`reading`) か書く先。
///
/// # 契約
/// - 拒む: コンソールの出力からの読み出しと、レジストリのキー・デスクトップ・ウィンドウステーション・ソケット・ディレクトリは Windows で測っていない
/// - 後: ファイル、パイプの端、NUL、書くときの標準出力と標準エラー。他のものと無いハンドルは `None` (`ERROR_INVALID_HANDLE`) @kani(transfer_targets) @test(sake::guests stdio::the_default_host_matches_windows)
const fn channel(object: Option<Object>, reading: bool) -> Result<Option<Channel>, Kernel32Case> {
    match object {
        Some(Object::File(key)) => Ok(Some(Channel::File(key))),
        Some(Object::ConsoleOutput(_)) if reading => Err(Kernel32Case::ReadConsoleOutput),
        Some(Object::ConsoleOutput(stream)) => Ok(Some(Channel::Stream(stream))),
        Some(Object::Pipe(end)) => Ok(Some(Channel::Pipe(end))),
        Some(Object::Null) => Ok(Some(Channel::Null)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Directory(_)) => Err(Kernel32Case::DirectoryHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(None),
    }
}

/// 読み書きの始め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// このエラーで断る。
    Refused(WinError),
    /// 読み出しが他のハンドルの錠とぶつかる: 失敗の結果を書いてから `ERROR_LOCK_VIOLATION` で断る。
    ReadBarred,
    /// 長さ 0: 要求を出さずに済む。
    Empty,
    /// ファイルの `offset` から読み書きする。
    File {
        /// 開いたファイル。
        file: FileKey,
        /// 今の位置。
        offset: u64,
    },
    /// コンソールへ書く。
    Console(Stream),
}

/// バッファ `buffer` の `len` バイトへ書けない理由。
fn unwritable(state: &mut dyn Reworking, buffer: Va, len: u32) -> Result<Option<WinError>, Halt> {
    match state.guest().writable(buffer, host_len(len)) {
        Ok(()) => Ok(None),
        Err(Halt::Fault(fault)) => Ok(Some(WinError::of_buffer(fault, Side::Out))),
        Err(halt) => Err(halt),
    }
}

/// 開いたファイル `file` を読む (`reading`) か書くことが許されているかと、他の要求の最中か、今の位置。
fn opened(state: &mut dyn Reworking, file: FileKey, reading: bool) -> Result<(bool, bool, u64), Halt> {
    let open = state.files().get(file).ok_or(Halt::Broken(Broken::State("ハンドルの指すファイルが無い")))?;
    let allowed = if reading { open.readable() } else { open.writable() };
    Ok((allowed, open.busy(), open.position()))
}

/// ハンドルの読み書きの始め方。`reading` ならバッファへ読み、そうでなければバッファから書く。
///
/// FILE_FLAG_OVERLAPPED のファイルは今の位置を持たないので、OVERLAPPED の無い読み書きは断る (guest/asyncio.golden の
/// `leaves.no_overlapped`)。
///
/// # Errors
/// コンソールの出力からの読み出しなど測っていないハンドル、パイプか NUL への `_lread`・`_lwrite`、同じファイルへの
/// 同時の同期の読み書き。
pub fn planned(state: &mut dyn Reworking, Asked { handle, buffer, len }: Asked, reading: bool) -> Result<Plan, Halt> {
    let refused = |case: Kernel32Case| Halt::Refused(case.into());
    let Some(channel) = channel(state.object(handle), reading).map_err(refused)? else {
        return Ok(Plan::Refused(WinError::INVALID_HANDLE));
    };
    let file = match channel {
        Channel::File(file) => file,
        Channel::Stream(stream) => return Ok(if len == 0 { Plan::Empty } else { Plan::Console(stream) }),
        Channel::Pipe(_) | Channel::Null => return Err(refused(Kernel32Case::HfileDevice)),
    };
    let (allowed, busy, offset) = opened(state, file, reading)?;
    if !allowed {
        return Ok(Plan::Refused(WinError::ACCESS_DENIED));
    }
    if state.overlapped(file) {
        if reading && let Some(error) = unwritable(state, buffer, len)? {
            return Ok(Plan::Refused(error));
        }
        return Ok(Plan::Refused(WinError::INVALID_PARAMETER));
    }
    if busy {
        return Err(refused(Kernel32Case::ConcurrentSyncReadWrite));
    }
    if len == 0 {
        return Ok(Plan::Empty);
    }
    let usage = if reading { Usage::Read } else { Usage::Write };
    let barred = state.files().barred(file, Span::within(Range { start: offset, len: u64::from(len) }), usage);
    if reading && let Some(error) = unwritable(state, buffer, len)? {
        return Ok(Plan::Refused(error));
    }
    Ok(match (barred, reading) {
        (true, true) => Plan::ReadBarred,
        (true, false) => Plan::Refused(WinError::LOCK_VIOLATION),
        (false, _) => Plan::File { file, offset },
    })
}
