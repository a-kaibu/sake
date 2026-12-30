//! つながりと向きを閉じる関数 (`shutdown`)。Windows 実機 (guest/winstream.golden・winudprules.golden) で測った。

use sake_winapi::args::{Number, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Live, Opened, done, error_of_denied, failed};
use crate::inet::Transport;
use crate::winsock::stream::How;

/// `shutdown(ソケット, 向き)`。2 より大きい向きは WSAEINVAL。UDP は向きを閉じて 0、TCP はつながっていなければ WSAENOTCONN。
///
/// # Errors
///
/// 番号を引けない使い方と、起こせないカーネルの失敗。
pub fn shutdown<L: Live>(mut live: L, (socket, how): (SocketHandle, Number)) -> Result<Answer, Halt> {
    let mut winsock = live.winsock();
    let Opened { key, transport, .. } = match winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(failed(error)),
    };
    let Some(how) = How::of(how.0) else { return Ok(failed(WinError::WSA_INVALID)) };
    let owner = winsock.owner(key);
    match transport {
        Transport::Datagram => winsock.machine.datagram_shutdown(owner, how),
        Transport::Stream => {
            if let Err(denied) = winsock.machine.shutdown(owner, how) {
                return Ok(failed(error_of_denied(denied)));
            }
        }
    }
    live.changed()?;
    Ok(done())
}
