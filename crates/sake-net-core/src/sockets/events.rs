//! `WSAEventSelect` と `WSAEnumNetworkEvents`。記録の規則は [`crate::winsock::network`]。
//!
//! Windows 実機 (guest/wsaselect.golden) で測った引数の扱い: 知らない種類の旗と、種類があるのに NULL のイベントは
//! WSAEINVAL、イベントでないハンドルは WSAENOTSOCK。種類が 0 なら選ぶのをやめ、イベントは見ない。選ぶとソケットは待たない
//! ソケットになる。取り出す先が NULL なら WSAEINVAL。エラー番号は、記録のある種類の欄だけを書く。

use sake_core::end::Broken;
use sake_kernel32_core::handles::{Handle, Object};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{self, Flags, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::blocking::{Blocking, Flow, blocking, told_after};
use super::{Opened, Winsock, done, failed};
use crate::cases::Ws2_32Case;
use crate::winsock::network::{Kind, Selection, Target};

/// FD_ALL_EVENTS。
const ALL_EVENTS: u32 = 0x3FF;

/// ハンドル `event` のイベントの、合図する先。
fn target(winsock: &Winsock<'_>, event: args::Handle) -> Option<Target> {
    match winsock.handles.get(Handle(event.0)) {
        Some(Object::Event(signal)) => Some(Target { process: winsock.process, object: signal.object }),
        _ => None,
    }
}

blocking!(
    /// `WSAEventSelect(ソケット, イベント, 種類)`。
    EventSelect, (SocketHandle, args::Handle, Flags), event_select
);
blocking!(
    /// `WSAEnumNetworkEvents(ソケット, イベント, 取り出す先)`。
    EnumNetworkEvents, (SocketHandle, args::Handle, Va), enum_network_events
);

/// 選んで、合図と保持を運ぶ。
fn event_select(state: &mut Blocking<'_>, arguments: (SocketHandle, args::Handle, Flags)) -> Result<Flow, Halt> {
    selected(state, arguments).map(|answer| told_after(answer, true))
}

/// 取り出して、イベントを下ろすのを運ぶ。
fn enum_network_events(state: &mut Blocking<'_>, arguments: (SocketHandle, args::Handle, Va)) -> Result<Flow, Halt> {
    enumerated(state, arguments).map(|answer| told_after(answer, true))
}

/// `WSAEventSelect` の答え。
fn selected(state: &mut Blocking<'_>, (socket, event, mask): (SocketHandle, args::Handle, Flags)) -> Result<Answer, Halt> {
    let Opened { key, transport, .. } = match state.winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(failed(error)),
    };
    if mask.0 & !ALL_EVENTS != 0 {
        return Ok(failed(WinError::WSA_INVALID));
    }
    let selection = if mask.0 == 0 {
        None
    } else if event.0 == 0 {
        return Ok(failed(WinError::WSA_INVALID));
    } else {
        match target(&state.winsock, event) {
            Some(target) => Some(Selection { target, mask: mask.0 }),
            None => return Ok(failed(WinError::WSA_NOT_SOCKET)),
        }
    };
    if selection.is_some() {
        state.winsock.entry(key)?.nonblocking = true;
    }
    let owner = state.winsock.owner(key);
    state.winsock.machine.event_select(owner, transport, selection, state.now);
    Ok(done())
}

/// `WSAEnumNetworkEvents` の答え。イベントがあれば下ろす。
fn enumerated(state: &mut Blocking<'_>, (socket, event, out): (SocketHandle, args::Handle, Va)) -> Result<Answer, Halt> {
    let Opened { key, .. } = match state.winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(failed(error)),
    };
    let lowered = match (event.0, target(&state.winsock, event)) {
        (0, _) => None,
        (_, Some(target)) => Some(target),
        (_, None) => return Ok(failed(WinError::WSA_NOT_SOCKET)),
    };
    if out.get() == 0 {
        return Ok(failed(WinError::WSA_INVALID));
    }
    let owner = state.winsock.owner(key);
    let taken = state.winsock.machine.event_take(owner, state.now);
    refuse_fault(state.guest.write(out, &taken.events.to_le_bytes()), Ws2_32Case::SocketBadPointer)?;
    for kind in Kind::ALL {
        if taken.events & kind.bit() != 0 {
            let code = taken.codes.get(kind.index()).copied().absent(Absent::NotFound, 0);
            let at = u32::try_from(kind.index()).map_err(|_| Halt::Broken(Broken::State("エラー番号の添字")))?;
            let field = out.wrapping_add(at.saturating_mul(4).saturating_add(4));
            refuse_fault(state.guest.write(field, &code.to_le_bytes()), Ws2_32Case::SocketBadPointer)?;
        }
    }
    if let Some(target) = lowered {
        state.winsock.machine.event_lower(target);
    }
    Ok(done())
}
