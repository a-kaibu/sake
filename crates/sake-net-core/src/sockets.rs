//! ws2_32 のソケットの関数が借りる状態と、番号からソケットを引く所。
//!
//! ソケットはハンドルの表の番号で、ws2_32 はその番号ごとの覚え ([`crate::socket`]) を別に持つ。Windows 実機
//! (guest/sockopen.golden・sockend.golden) で測った規則: どの関数も、WSAStartup の前と最後の WSACleanup の後は
//! WSANOTINITIALISED (10093)、ソケットでない番号は WSAENOTSOCK (10038) で SOCKET_ERROR。成功は最後のエラーを 0 にする。

pub mod blocking;
pub mod bound;
pub mod connect;
pub mod datagram;
pub mod events;
pub mod free;
pub mod halting;
pub mod ioctl;
pub mod listed;
pub mod make;
pub mod name;
pub mod options;
pub mod pieces;
pub mod select;
pub mod stream;
pub mod vectored;
pub mod waiting;
#[cfg(test)]
mod tests;

use kome::ProcessId;
use sake_core::end::Broken;
use sake_kernel32_core::handles::{Handle, Handles, NetOwner, Object, SocketKey};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Ws2_32Case;
use crate::inet::{Endpoint, Transport};
use crate::socket::{Family, Held, Kind, Lookup, Refusal, Socket, Sockets};
use crate::winsock::stream::Failure;
use crate::winsock::{Denied, Machine, NAME, read, written};

/// INVALID_SOCKET と SOCKET_ERROR。
pub const SOCKET_ERROR: u32 = u32::MAX;
/// AF_INET。
pub const AF_INET: u16 = 2;

/// 開いているソケットの表。通し番号は [`SocketKey`]。
pub type Table = Sockets<Handle, SocketKey>;

/// ソケットの関数が借りる状態。
pub struct Winsock<'a> {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub started: u32,
    /// ソケットの覚え。
    pub table: &'a mut Table,
    /// プロセスのハンドルの表。
    pub handles: &'a mut Handles,
    /// 機械の中の通信の表。
    pub machine: &'a mut Machine<NetOwner>,
    /// 呼んだプロセス。
    pub process: ProcessId,
}

/// 呼び出しの間、ソケットの状態を借り直し、止まっているスレッドを起こせるもの。
pub trait Live {
    /// ソケットの状態。
    fn winsock(&mut self) -> Winsock<'_>;

    /// 表が変わったので、止まっているスレッドを全て起こす。
    ///
    /// # Errors
    ///
    /// 起こせないカーネルの失敗。
    fn changed(&mut self) -> Result<(), Halt>;
}

/// 開いているソケットの通し番号と、種類と家族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// 通し番号。
    pub key: SocketKey,
    /// TCP か UDP か。
    pub transport: Transport,
    /// 番地の家族。
    pub family: Family,
}

/// SOCKET_ERROR を返して、最後のエラーを `error` にする答え。
#[must_use]
pub const fn failed(error: WinError) -> Answer {
    Answer::fail(error, SOCKET_ERROR)
}

/// 最後のエラーを 0 にして 0 を返す答え。
#[must_use]
pub const fn done() -> Answer {
    Answer::fail(WinError::SUCCESS, 0)
}

/// 通信の表の答え `answer` の返事。
#[must_use]
pub const fn answered(answer: Result<(), Denied>) -> Answer {
    match answer {
        Ok(()) => done(),
        Err(denied) => failed(error_of_denied(denied)),
    }
}

/// 拒む理由 `refusal` の Windows のエラー。
#[must_use]
pub const fn error_of(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::Invalid => WinError::WSA_INVALID,
        Refusal::Fault => WinError::WSA_FAULT,
        Refusal::FamilyNotSupported => WinError::WSA_FAMILY_NOT_SUPPORTED,
        Refusal::ProtocolNotSupported => WinError::WSA_PROTOCOL_NOT_SUPPORTED,
        Refusal::KindNotSupported => WinError::WSA_KIND_NOT_SUPPORTED,
    }
}

/// 通信の表が拒む理由 `denied` の Windows のエラー。
#[must_use]
pub const fn error_of_denied(denied: Denied) -> WinError {
    match denied {
        Denied::Invalid => WinError::WSA_INVALID,
        Denied::AddressInUse => WinError::WSA_ADDRESS_IN_USE,
        Denied::AddressNotAvailable => WinError::WSA_ADDRESS_NOT_AVAILABLE,
        Denied::OperationNotSupported => WinError::WSA_OPERATION_NOT_SUPPORTED,
        Denied::WouldBlock => WinError::WSA_WOULD_BLOCK,
        Denied::AlreadyConnecting => WinError::WSA_ALREADY,
        Denied::AlreadyConnected => WinError::WSA_IS_CONNECTED,
        Denied::NotConnected => WinError::WSA_NOT_CONNECTED,
        Denied::Shutdown => WinError::WSA_SHUTDOWN,
        Denied::Aborted => WinError::WSA_CONNECTION_ABORTED,
        Denied::Reset => WinError::WSA_CONNECTION_RESET,
        Denied::MessageTooLong => WinError::WSA_MESSAGE_SIZE,
        Denied::Forbidden => WinError::WSA_ACCESS,
        Denied::NetworkUnreachable => WinError::WSA_NETWORK_UNREACHABLE,
    }
}

/// 接続が失敗した理由 `failure` の Windows のエラー。
#[must_use]
pub const fn told(failure: Failure) -> WinError {
    match failure {
        Failure::Refused => WinError::WSA_CONNECTION_REFUSED,
        Failure::Unreachable => WinError::WSA_NETWORK_UNREACHABLE,
        Failure::NoAddress => WinError::WSA_ADDRESS_NOT_AVAILABLE,
        Failure::TimedOut => WinError::WSA_TIMED_OUT,
    }
}

impl Winsock<'_> {
    /// ハンドルの表で番号 `handle` が指す物。
    #[must_use]
    pub fn held(&self, handle: Handle) -> Held<SocketKey> {
        match self.handles.get(handle) {
            None => Held::Nothing,
            Some(Object::Socket(key)) => Held::Socket(key),
            Some(_) => Held::Other,
        }
    }

    /// 番号 `socket` のソケット。始めていなければ WSANOTINITIALISED、ソケットでなければ WSAENOTSOCK。
    ///
    /// # Errors
    ///
    /// 閉じたハンドルの覚えの残る番号と、下位の 2 ビットを立てた番号は扱わない。
    pub fn find(&self, socket: u32) -> Result<Result<SocketKey, WinError>, Halt> {
        if self.started == 0 {
            return Ok(Err(WinError::WSA_NOT_INITIALISED));
        }
        let handle = Handle(socket);
        match self.table.lookup(handle, self.held(handle)) {
            Lookup::Open(key) => Ok(Ok(key)),
            Lookup::Closed(_) | Lookup::Reused => Err(Halt::Refused(Ws2_32Case::SocketHandleClosed.into())),
            Lookup::Alias => Err(Halt::Refused(Ws2_32Case::SocketLowBits.into())),
            Lookup::Unknown => Ok(Err(WinError::WSA_NOT_SOCKET)),
        }
    }

    /// 通し番号 `key` の覚え。
    ///
    /// # Errors
    ///
    /// 覚えが無い (引いた後に消えた)。
    pub fn entry(&mut self, key: SocketKey) -> Result<&mut Socket<Handle>, Halt> {
        self.table.get_mut(key).ok_or(Halt::Broken(Broken::State("確かめたソケットの覚えが無い")))
    }

    /// 番号 `socket` のソケットの、通し番号と種類と家族。断るエラーは [`Self::find`] のもの。
    ///
    /// # Errors
    ///
    /// [`Self::find`] と [`Self::entry`] の扱わない使い方。
    pub fn opened(&mut self, socket: u32) -> Result<Result<Opened, WinError>, Halt> {
        let key = match self.find(socket)? {
            Ok(key) => key,
            Err(error) => return Ok(Err(error)),
        };
        let (transport, family) = self.traits(key)?;
        Ok(Ok(Opened { key, transport, family }))
    }

    /// 通し番号 `key` のソケットの運び方と家族。
    ///
    /// # Errors
    ///
    /// [`Self::entry`] の失敗。
    pub fn traits(&mut self, key: SocketKey) -> Result<(Transport, Family), Halt> {
        let entry = self.entry(key)?;
        let transport = match entry.kind {
            Kind::Stream { .. } => Transport::Stream,
            Kind::Datagram => Transport::Datagram,
        };
        Ok((transport, entry.family))
    }

    /// 呼んだプロセスのソケット `key` の、通信の表での名前。
    #[must_use]
    pub const fn owner(&self, key: SocketKey) -> NetOwner {
        NetOwner::Guest(self.process, key)
    }
}

/// `address` の sockaddr_in の家族と、番地と port。
///
/// # Errors
///
/// 読めない番地は扱わない。
pub fn read_name(guest: &mut Guest<'_>, address: Va) -> Result<(u16, Endpoint), Halt> {
    let name = refuse_fault(guest.read::<NAME>(address), Ws2_32Case::SocketBadPointer)?;
    Ok(read(name))
}

/// AF_INET の宛先 `(address, length)`。NULL か 16 に足りなければ WSAEFAULT、家族が違えば WSAEAFNOSUPPORT。
///
/// # Errors
///
/// 読めない番地は扱わない。
pub fn destination(guest: &mut Guest<'_>, (address, length): (Va, u32)) -> Result<Result<Endpoint, WinError>, Halt> {
    if address.get() == 0 || length.cast_signed() < 16 {
        return Ok(Err(WinError::WSA_FAULT));
    }
    let (named, to) = read_name(guest, address)?;
    Ok(if named == AF_INET { Ok(to) } else { Err(WinError::WSA_FAMILY_NOT_SUPPORTED) })
}

/// 長さの入れ物 `length` の値が sockaddr_in の 16 に足りないか。
///
/// # Errors
///
/// 読めない入れ物は扱わない。
pub fn too_short(guest: &mut Guest<'_>, length: Va) -> Result<bool, Halt> {
    let room = refuse_fault(guest.read::<4>(length), Ws2_32Case::SocketBadPointer)?;
    Ok(i32::from_le_bytes(room) < 16)
}

/// `out` へ sockaddr_in の `name` を、`length` へ 16 を書く。
///
/// # Errors
///
/// 書けない入れ物は扱わない。
pub fn put_name(guest: &mut Guest<'_>, (out, length): (Va, Va), name: Endpoint) -> Result<(), Halt> {
    refuse_fault(guest.write(out, &written(name)), Ws2_32Case::SocketBadPointer)?;
    refuse_fault(guest.write(length, &16u32.to_le_bytes()), Ws2_32Case::SocketBadPointer)
}

/// 番地と長さの入れ物 `(out, length)` へ `name` を書いて 0。NULL か 16 に足りない長さは WSAEFAULT で何も書かない。
///
/// # Errors
///
/// 読めないか書けない入れ物は扱わない。
pub fn write_name(guest: &mut Guest<'_>, (out, length): (Va, Va), name: Endpoint) -> Result<Answer, Halt> {
    if out.get() == 0 || length.get() == 0 || too_short(guest, length)? {
        return Ok(failed(WinError::WSA_FAULT));
    }
    put_name(guest, (out, length), name)?;
    Ok(done())
}
