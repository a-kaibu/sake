//! ソケットを作る・閉じる関数 (`socket`・`closesocket`)。

use sake_kernel32_core::handles::{Handle, Object, SocketKey};
use sake_winapi::args::{AddressFamily, Protocol, SocketHandle, SocketKind};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Winsock, done, error_of, failed};
use crate::cases::Ws2_32Case;
use crate::socket::{Asked, Choice, Close, Family, choose};

/// ソケットを作ったことの覚え。
pub trait Marks {
    /// プログラムがソケットを作った。
    fn socket_made(&mut self);
}

/// socket の借りる状態。
pub struct Making<'a, M> {
    /// ソケットの状態。
    pub winsock: Winsock<'a>,
    /// 作ったことの覚え。
    pub marks: M,
}

/// `socket(家族, 種類, 手順)`。始めていなければ WSANOTINITIALISED、他は [`choose`] のソケットのハンドルか、そのエラー。
///
/// # Errors
///
/// 測っていない組合せと、通し番号かハンドルの表の終わりは扱わない。
pub fn socket<M: Marks>(mut state: Making<'_, M>, (family, kind, protocol): (AddressFamily, SocketKind, Protocol)) -> Result<Answer, Halt> {
    let winsock = &mut state.winsock;
    if winsock.started == 0 {
        return Ok(failed(WinError::WSA_NOT_INITIALISED));
    }
    let kind = match choose(Asked { family: family.0, kind: kind.0, protocol: protocol.0 }) {
        Choice::Make(kind) => kind,
        Choice::Refuse(refusal) => return Ok(failed(error_of(refusal))),
        Choice::Unmeasured => return Err(Halt::Refused(Ws2_32Case::UnmeasuredSocketArgs.into())),
    };
    let serial = winsock.table.serial().ok_or(Halt::Refused(Ws2_32Case::SocketsExhausted.into()))?;
    let key = SocketKey(serial);
    let handle = winsock.handles.insert(Object::Socket(key)).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    winsock.table.add(key, handle, (kind, Family::of(family.0)));
    state.marks.socket_made();
    Ok(Answer::fail(WinError::SUCCESS, handle.0))
}

/// `closesocket(ソケット)`。覚えと (残っていれば) ハンドルを消す。
///
/// # Errors
///
/// 閉じた後で別の物が同じ番号を使っているソケットは扱わない。
pub fn closesocket(winsock: Winsock<'_>, (socket,): (SocketHandle,)) -> Result<Answer, Halt> {
    if winsock.started == 0 {
        return Ok(failed(WinError::WSA_NOT_INITIALISED));
    }
    let handle = Handle(socket.0);
    let held = winsock.held(handle);
    match winsock.table.close(handle, held) {
        Close::Closed { remove_handle: true } => {
            winsock.handles.remove(handle);
        }
        Close::Closed { remove_handle: false } => {}
        Close::Reused => return Err(Halt::Refused(Ws2_32Case::SocketHandleClosed.into())),
        Close::NotSocket => return Ok(failed(WinError::WSA_NOT_SOCKET)),
    }
    Ok(done())
}
