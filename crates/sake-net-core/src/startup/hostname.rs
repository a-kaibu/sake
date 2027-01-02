//! `gethostname`・`GetHostNameW`: この機械の名前 (kernel32 の GetComputerName と同じ名前)。
//!
//! Windows 実機 (guest/hostname.golden) で測った。成功は最後のエラーを 0 にする。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Ws2_32Case;

/// SOCKET_ERROR。
const SOCKET_ERROR: u32 = 0xFFFF_FFFF;

/// 名前を尋ねる関数が借りる状態。
pub struct Asking<'a> {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub started: u32,
    /// この機械の名前 (ASCII)。
    pub host: &'a [u8],
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// 名前と終わりの 0 を、`wide` なら UTF-16 で `buffer` へ書く。`length` は終わりの 0 を含む文字の数の入れ物の大きさ。
fn named(mut state: Asking<'_>, wide: bool, (buffer, length): (Va, Number)) -> Result<Answer, Halt> {
    if state.started == 0 {
        return Ok(Answer::fail(WinError::WSA_NOT_INITIALISED, SOCKET_ERROR));
    }
    let fits = i32::try_from(length.0).is_ok_and(|length| usize::try_from(length).is_ok_and(|length| length > state.host.len()));
    if buffer.get() == 0 || !fits {
        return Ok(Answer::fail(WinError::WSA_FAULT, SOCKET_ERROR));
    }
    let mut bytes = Vec::new();
    for &unit in state.host.iter().chain(&[0]) {
        bytes.push(unit);
        if wide {
            bytes.push(0);
        }
    }
    refuse_fault(state.guest.write(buffer, &bytes), Ws2_32Case::TextBufferFreed)?;
    Ok(Answer::fail(WinError::SUCCESS, 0))
}

/// `gethostname(name, namelen)`。
///
/// # Errors
///
/// 書けない入れ物は扱わない。
pub fn gethostname(state: Asking<'_>, args: (Va, Number)) -> Result<Answer, Halt> {
    named(state, false, args)
}

/// `GetHostNameW(name, namelen)`。
///
/// # Errors
///
/// [`gethostname`] と同じ。
pub fn get_host_name_w(state: Asking<'_>, args: (Va, Number)) -> Result<Answer, Halt> {
    named(state, true, args)
}
