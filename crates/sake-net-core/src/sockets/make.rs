//! ソケットを作る・閉じる関数 (`socket`・`WSASocket`・`closesocket`)。

use sake_kernel32_core::handles::{Handle, Object, SocketKey};
use sake_winapi::args::{AddressFamily, Flags, Number, Protocol, SocketHandle, SocketKind};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Winsock, done, error_of, failed};
use crate::cases::Ws2_32Case;
use crate::socket::{Asked, Choice, Close, Family, Inheritance, Kind, choose, flagged};

/// WSAPROTOCOL_INFO の dwCatalogEntryId の位置。
const CATALOG_ENTRY: u32 = 36;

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
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// `socket(家族, 種類, 手順)`。始めていなければ WSANOTINITIALISED、他は [`choose`] のソケットのハンドルか、そのエラー。
///
/// # Errors
///
/// 測っていない組合せと、通し番号かハンドルの表の終わりは扱わない。
pub fn socket<M: Marks>(mut state: Making<'_, M>, (family, kind, protocol): (AddressFamily, SocketKind, Protocol)) -> Result<Answer, Halt> {
    match chosen(&state.winsock, Asked { family: family.0, kind: kind.0, protocol: protocol.0 })? {
        Ok(kind) => made(&mut state, (kind, Family::of(family.0)), Inheritance::Inherited),
        Err(error) => Ok(failed(error)),
    }
}

/// `WSASocketA/W(家族, 種類, 手順, WSAPROTOCOL_INFO, 群, 旗)`。
///
/// # Errors
///
/// [`socket`] の扱わない使い方と、目録の番号のある WSAPROTOCOL_INFO。
pub fn wsa_socket<M: Marks>(mut state: Making<'_, M>, (family, kind, protocol, info, group, flags): (AddressFamily, SocketKind, Protocol, Va, Number, Flags)) -> Result<Answer, Halt> {
    // WSAPROTOCOL_INFO は家族・種類・手順より先に確かめる。
    if state.winsock.started != 0 && info.get() != 0 {
        let entry = refuse_fault(state.guest.read::<4>(Va::new(info.get().wrapping_add(CATALOG_ENTRY))), Ws2_32Case::SocketBadPointer)?;
        // 目録に無い WSAPROTOCOL_INFO は WSAEINVAL。目録の番号は WSAEnumProtocols と WSADuplicateSocket が渡すもの。
        return if u32::from_le_bytes(entry) == 0 { Ok(failed(WinError::WSA_INVALID)) } else { Err(Halt::Refused(Ws2_32Case::ProtocolInfo.into())) };
    }
    let kind = match chosen(&state.winsock, Asked { family: family.0, kind: kind.0, protocol: protocol.0 })? {
        Ok(kind) => kind,
        Err(error) => return Ok(failed(error)),
    };
    // 群は 0・SG_UNCONSTRAINED_GROUP・SG_CONSTRAINED_GROUP だけ。
    let Some(inheritance) = flagged(flags.0, kind).filter(|_| group.0 <= 2) else { return Ok(failed(WinError::WSA_INVALID)) };
    made(&mut state, (kind, Family::of(family.0)), inheritance)
}

/// 引数の選ぶソケットか、断るエラー。
fn chosen(winsock: &Winsock<'_>, asked: Asked) -> Result<Result<Kind, WinError>, Halt> {
    if winsock.started == 0 {
        return Ok(Err(WinError::WSA_NOT_INITIALISED));
    }
    match choose(asked) {
        Choice::Make(kind) => Ok(Ok(kind)),
        Choice::Refuse(refusal) => Ok(Err(error_of(refusal))),
        Choice::Unmeasured => Err(Halt::Refused(Ws2_32Case::UnmeasuredSocketArgs.into())),
    }
}

/// ソケットを作って、そのハンドルを返す。
fn made<M: Marks>(state: &mut Making<'_, M>, (kind, family): (Kind, Family), inheritance: Inheritance) -> Result<Answer, Halt> {
    let winsock = &mut state.winsock;
    let serial = winsock.table.serial().ok_or(Halt::Refused(Ws2_32Case::SocketsExhausted.into()))?;
    let key = SocketKey(serial);
    let handle = winsock.handles.insert(Object::Socket(key)).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    winsock.handles.set_inherited(handle, inheritance == Inheritance::Inherited);
    winsock.table.add(key, handle, (kind, family, inheritance));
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
