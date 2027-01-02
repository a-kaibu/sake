//! ソケットの設定と名前 (`setsockopt`・`getsockopt`・`ioctlsocket`)。
//!
//! 値の形と長さの規則は [`crate::socket`] (Windows 実機の guest/sockopen.golden・sockend.golden で測った)。SO_ERROR は、
//! 失敗した待たない接続の後はその理由のエラー。

use sake_core::end::Broken;
use sake_kernel32_core::handles::SocketKey;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Capacity, IoctlCode, SockOptLevel, SockOptName, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Winsock, done, error_of, failed, told};
use crate::cases::Ws2_32Case;
use crate::socket::ioctl::{FIONBIO, FIONREAD};
use crate::socket::{Got, Kind, Named, SocketOption, got, option_of};

/// 設定の関数の借りる状態。
pub struct Options<'a> {
    /// ソケットの状態。
    pub winsock: Winsock<'a>,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// いまの時刻 (ナノ秒)。
    pub now: u64,
}

/// 扱わない設定。
fn unmeasured() -> Halt {
    Halt::Refused(Ws2_32Case::UnmeasuredSocketOption.into())
}

/// `address` の 4 バイトを読む。
pub(super) fn word(guest: &mut Guest<'_>, address: Va) -> Result<u32, Halt> {
    refuse_fault(guest.read::<4>(address), Ws2_32Case::SocketBadPointer).map(u32::from_le_bytes)
}

/// `address` へ `bytes` を書く。
pub(super) fn put(guest: &mut Guest<'_>, address: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(address, bytes), Ws2_32Case::SocketBadPointer)
}

/// `getsockopt(ソケット, 段, 番号, 入れ物, 長さの入れ物)`。[`got`] の値と長さを書いて 0。
///
/// # Errors
///
/// 測っていない設定、読めないか書けない引数、負の長さは扱わない。
pub fn getsockopt(mut state: Options<'_>, (socket, level, name, value, length): (SocketHandle, SockOptLevel, SockOptName, Va, Va)) -> Result<Answer, Halt> {
    let key = match state.winsock.find(socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(failed(error)),
    };
    let option = option_of(Named { level: level.0, name: name.0 }).ok_or_else(unmeasured)?;
    let kind = state.winsock.entry(key)?.kind;
    let room = word(&mut state.guest, length)?;
    if room > i32::MAX.unsigned_abs() {
        return Err(unmeasured());
    }
    let answer = match got(kind, option, room) {
        Got::Word(_) if option == SocketOption::Error => {
            let owner = state.winsock.owner(key);
            let machine = &*state.winsock.machine;
            if machine.failed(owner) {
                return Err(unmeasured());
            }
            Got::Word(machine.failure_by_now(owner, state.now).map(|failure| told(failure).number()).absent(Absent::NotFound, 0))
        }
        other @ (Got::Byte(_) | Got::Word(_) | Got::Refused(..)) => other,
    };
    let bytes = match answer {
        Got::Byte(byte) => vec![byte],
        Got::Word(word) => word.to_le_bytes().to_vec(),
        Got::Refused(refusal, told) => {
            if let Some(told) = told {
                put(&mut state.guest, length, &told.to_le_bytes())?;
            }
            return Ok(failed(error_of(refusal)));
        }
    };
    let told = u32::try_from(bytes.len()).map_err(|_| Halt::Broken(Broken::State("設定の値の長さ")))?;
    put(&mut state.guest, value, &bytes)?;
    put(&mut state.guest, length, &told.to_le_bytes())?;
    Ok(done())
}

/// `setsockopt(ソケット, 段, 番号, 値, 長さ)`。TCP_NODELAY を値の初めのバイトで立てるか下ろす。
///
/// # Errors
///
/// TCP_NODELAY でない設定、読めない値、負の長さは扱わない。
pub fn setsockopt(mut state: Options<'_>, (socket, level, name, value, length): (SocketHandle, SockOptLevel, SockOptName, Va, Capacity)) -> Result<Answer, Halt> {
    let key = match state.winsock.find(socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(failed(error)),
    };
    match option_of(Named { level: level.0, name: name.0 }) {
        Some(SocketOption::NoDelay) if length.0 <= i32::MAX.unsigned_abs() => {}
        Some(_) | None => return Err(unmeasured()),
    }
    if state.winsock.entry(key)?.kind == Kind::Datagram {
        return Ok(failed(WinError::WSA_INVALID));
    }
    if value.get() == 0 || length.0 == 0 {
        return Ok(failed(WinError::WSA_FAULT));
    }
    let [first] = refuse_fault(state.guest.read::<1>(value), Ws2_32Case::SocketBadPointer)?;
    state.winsock.entry(key)?.kind = Kind::Stream { nodelay: first != 0 };
    Ok(done())
}

/// `ioctlsocket(ソケット, 命令, 引数)`。FIONBIO は待たないかを変え、FIONREAD は読んでいない長さを書く。
///
/// # Errors
///
/// FIONBIO と FIONREAD でない命令、読み書きできない引数は扱わない。
pub fn ioctlsocket(mut state: Options<'_>, (socket, command, argument): (SocketHandle, IoctlCode, Va)) -> Result<Answer, Halt> {
    let key = match state.winsock.find(socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(failed(error)),
    };
    if command.0 == FIONREAD {
        let available = available(&mut state, key)?;
        put(&mut state.guest, argument, &available.to_le_bytes())?;
        return Ok(done());
    }
    if command.0 != FIONBIO {
        return Err(Halt::Refused(Ws2_32Case::UnmeasuredSocketCommand.into()));
    }
    let on = word(&mut state.guest, argument)?;
    Ok(match set_blocking(&mut state, key, on)? {
        Ok(()) => done(),
        Err(error) => failed(error),
    })
}

/// `FIONREAD` の答え。繋がっていない TCP は 0。
pub(super) fn available(state: &mut Options<'_>, key: SocketKey) -> Result<u32, Halt> {
    let kind = state.winsock.entry(key)?.kind;
    let owner = state.winsock.owner(key);
    let machine = &*state.winsock.machine;
    let available = match kind {
        Kind::Datagram => machine.datagram_available(owner),
        Kind::Stream { .. } if machine.remote(owner).is_some() => machine.available(owner),
        Kind::Stream { .. } => 0,
    };
    u32::try_from(available).map_err(|_| Halt::Broken(Broken::State("読んでいない長さ")))
}

/// `FIONBIO`。`WSAEventSelect` の効いたソケットは待つ形に戻せない。
pub(super) fn set_blocking(state: &mut Options<'_>, key: SocketKey, on: u32) -> Result<Result<(), WinError>, Halt> {
    let owner = state.winsock.owner(key);
    if on == 0 && state.winsock.machine.event_selected(owner) {
        return Ok(Err(WinError::WSA_INVALID));
    }
    state.winsock.entry(key)?.nonblocking = on != 0;
    Ok(Ok(()))
}
