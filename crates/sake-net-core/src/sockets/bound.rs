//! ソケットの番地と待ち受け (`bind`・`listen`・`getsockname`)。
//!
//! 誰が番地と port を持つかの規則は [`crate::winsock`]。Windows 実機 (guest/winbind.golden) で測った断り方の順は、
//! ソケットでない番号、短いか NULL の番地 (WSAEFAULT)、番地を持っている (WSAEINVAL)、家族の違い (WSAEAFNOSUPPORT)、番地と port。

use sake_kernel32_core::handles::NetOwner;
use sake_winapi::args::{DataLength, Number, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{AF_INET, Opened, Winsock, answered, failed, read_name, write_name};
use crate::cases::Ws2_32Case;
use crate::inet::Endpoint;
use crate::socket::Family;
use crate::winsock::Machine;

/// sockaddr_in6 の大きさ。
const NAME6: i32 = 28;

/// 番地を読み書きする関数の借りる状態。
pub struct Naming<'a> {
    /// ソケットの状態。
    pub winsock: Winsock<'a>,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// `bind(ソケット, 番地, 長さ)`。
///
/// # Errors
///
/// 読めない番地と、AF_INET6 のソケットの AF_INET6 の番地は扱わない。
pub fn bind(mut state: Naming<'_>, (socket, address, length): (SocketHandle, Va, DataLength)) -> Result<Answer, Halt> {
    let Opened { key, transport, family } = match state.winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(failed(error)),
    };
    let needed = match family {
        Family::Inet => 16,
        Family::Inet6 => NAME6,
    };
    if address.get() == 0 || length.0.cast_signed() < needed {
        return Ok(failed(WinError::WSA_FAULT));
    }
    let (named, wanted) = read_name(&mut state.guest, address)?;
    let owner = state.winsock.owner(key);
    if state.winsock.machine.name(owner).is_some() {
        return Ok(failed(WinError::WSA_INVALID));
    }
    match family {
        Family::Inet if named == AF_INET => {}
        Family::Inet6 if named != AF_INET => return Err(Halt::Refused(Ws2_32Case::UnmeasuredInet6Name.into())),
        Family::Inet | Family::Inet6 => return Ok(failed(WinError::WSA_FAMILY_NOT_SUPPORTED)),
    }
    Ok(answered(state.winsock.machine.bind(owner, transport, wanted)))
}

/// `listen(ソケット, 待たせる数)`。番地を持つ TCP のソケットは待ち受けて 0。
///
/// # Errors
///
/// [`Winsock::opened`] の扱わない使い方。
pub fn listen(mut winsock: Winsock<'_>, (socket, backlog): (SocketHandle, Number)) -> Result<Answer, Halt> {
    let Opened { key, transport, .. } = match winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(failed(error)),
    };
    let owner = winsock.owner(key);
    Ok(answered(winsock.machine.listen(owner, transport, backlog.0.cast_signed())))
}

/// 通信の表が覚える、ソケットの番地の一つ。
struct Asked {
    /// 表から番地を引く。
    of: fn(&Machine<NetOwner>, NetOwner) -> Option<Endpoint>,
    /// 番地が無いときのエラー。
    missing: WinError,
}

/// ソケット `socket` の番地 `asked` を、番地と長さの入れ物へ書く。
fn told_name(mut state: Naming<'_>, (socket, out, length): (SocketHandle, Va, Va), asked: Asked) -> Result<Answer, Halt> {
    let key = match state.winsock.find(socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(failed(error)),
    };
    let owner = state.winsock.owner(key);
    let Some(name) = (asked.of)(state.winsock.machine, owner) else { return Ok(failed(asked.missing)) };
    write_name(&mut state.guest, (out, length), name)
}

/// `getsockname(ソケット, 番地, 長さの入れ物)`。番地が無ければ WSAEINVAL。
///
/// # Errors
///
/// 読めないか書けない引数は扱わない。
pub fn getsockname(state: Naming<'_>, args: (SocketHandle, Va, Va)) -> Result<Answer, Halt> {
    told_name(state, args, Asked { of: |machine, owner| machine.name(owner), missing: WinError::WSA_INVALID })
}

/// `getpeername(ソケット, 番地, 長さの入れ物)`。つながっていなければ WSAENOTCONN。
///
/// # Errors
///
/// 読めないか書けない引数は扱わない。
pub fn getpeername(state: Naming<'_>, args: (SocketHandle, Va, Va)) -> Result<Answer, Halt> {
    told_name(state, args, Asked { of: |machine, owner| machine.remote(owner), missing: WinError::WSA_NOT_CONNECTED })
}
