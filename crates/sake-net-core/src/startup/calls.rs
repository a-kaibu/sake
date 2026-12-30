//! ws2_32 の始まりと終わりの関数 (`WSAStartup`・`WSACleanup`・`WSAGetLastError`)。
//!
//! 全て Windows 実機 (guest/wsastart.golden) で測った:
//! - WSAStartup は WSADATA に、使う版・最高の版 2.2・説明 "WinSock 2.0"・状態 "Running"・ソケットの最大数と UDP の最大の
//!   大きさ (1.1 だけ 0x7FFF と 0xFFBB、他は 0) を書く。使う版は頼んだ版 (2.2 より上なら 2.2)。主の版 0 は
//!   WSAVERNOTSUPPORTED (10092) を返すが、WSADATA は 2.2 として書き、始めた数に入れない。
//! - 始めた数が 0 のときに成功した WSAStartup は最後のエラーを 0 にし (全て返した後も。guest/sockend.golden の open.restart)、他と失敗は変えない。
//! - WSACleanup は始めた数があれば一つ減らして 0 と最後のエラー 0、無ければ SOCKET_ERROR (-1) と WSANOTINITIALISED (10093)。
//! - WSAGetLastError は最後のエラー (GetLastError と同じ値)。

#[cfg(test)]
mod tests;

use sake_winapi::args::WsaVersion;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WsaDataOut;
use sake_winapi::step::{Answer, Halt, LastError, Operation, Step, refuse_fault};

use super::negotiate;
use crate::cases::Ws2_32Case;

/// WSAVERNOTSUPPORTED。
const WSAVERNOTSUPPORTED: u32 = 10092;
/// SOCKET_ERROR。
const SOCKET_ERROR: u32 = 0xFFFF_FFFF;

/// WSAStartup の借りる状態。
pub struct Starting<'a> {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub started: &'a mut u32,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// WSACleanup の借りる物。
pub trait Session {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    fn started(&mut self) -> &mut u32;

    /// 呼んだプロセスのソケットを全て閉じ、止まっているスレッドを起こす。
    ///
    /// # Errors
    ///
    /// 起こせないカーネルの失敗。
    fn close_all(&mut self) -> Result<(), Halt>;
}

/// `WSAStartup(版, WSADATA)`。
///
/// # Errors
///
/// 測っていない版、NULL か書けない WSADATA は扱わない。書けなければ始めた数は変えない。
pub fn wsa_startup(mut state: Starting<'_>, (requested, data): (WsaVersion, WsaDataOut)) -> Result<Answer, Halt> {
    let [low, high, ..] = requested.0.to_le_bytes();
    let version = u16::from_le_bytes([low, high]);
    let negotiated = negotiate(version).ok_or(Halt::Refused(Ws2_32Case::UnmeasuredWinsockVersion.into()))?;
    if data.at().get() == 0 {
        return Err(Halt::Refused(Ws2_32Case::NullWsaData.into()));
    }
    for (at, bytes) in negotiated.writes(data.at().get(), data.width()) {
        refuse_fault(state.guest.write(Va::new(at), &bytes), Ws2_32Case::UnwritableWsaData)?;
    }
    if !negotiated.supported {
        return Ok(Answer::new(WSAVERNOTSUPPORTED));
    }
    let first = *state.started == 0;
    *state.started = state.started.saturating_add(1);
    Ok(if first { Answer::fail(WinError::SUCCESS, 0) } else { Answer::new(0) })
}

/// `WSACleanup()`。最後の一つを返すと、プロセスのソケットを全て閉じる (guest/sockend.golden の open.*)。
///
/// # Errors
///
/// 閉じる物の失敗。
pub fn wsa_cleanup<S: Session>(mut session: S, (): ()) -> Result<Answer, Halt> {
    let Some(left) = session.started().checked_sub(1) else { return Ok(Answer::fail(WinError::WSA_NOT_INITIALISED, SOCKET_ERROR)) };
    *session.started() = left;
    if left == 0 {
        session.close_all()?;
    }
    Ok(Answer::fail(WinError::SUCCESS, 0))
}

/// `WSAGetLastError()`。
pub struct GetLastError;

impl Operation for GetLastError {
    type Args = ();
    type State<'a> = ();
    type Ask = LastError;
    type Next = ();

    fn start((): (), (): ()) -> Result<Step<LastError, ()>, Halt> {
        Ok(Step::Ask(LastError, ()))
    }

    fn resume((): (), (): (), error: u32) -> Result<Step<LastError, ()>, Halt> {
        Ok(Step::Done(Answer::new(error)))
    }
}
