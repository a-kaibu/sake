//! UDP の `sendto`・`recvfrom` と、UDP の `send`・`recv`。届け方の規則は [`crate::winsock::datagram`]。Windows 実機
//! (guest/winudp.golden・winudprules.golden) で測った引数の扱い:
//! - 読めない内容と負の長さと 16 に足りない宛先は WSAEFAULT。宛先が NULL なら `connect` の相手へ送る。
//! - 送る旗は MSG_DONTROUTE だけ、受ける旗は MSG_PEEK だけを受け付け、測った他の旗は WSAEOPNOTSUPP。
//! - 受けは、伝文より入れ物が小さければ入る分を書いて WSAEMSGSIZE で、残りは捨てる。番地の入れ物が 16 に足りなければ
//!   WSAEFAULT で、伝文は残る。
//! - TCP のソケットの `sendto` は宛先を見ない `send`、`recvfrom` は番地を書かない `recv` で、番地を持たなければ WSAEINVAL。

use sake_core::end::Broken;
use sake_kernel32_core::handles::SocketKey;
use sake_winapi::args::{DataLength, Flags, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use super::blocking::{Blocking, Call, Flow, Outcome, Tried, Waiting, blocking, told_after};
use super::stream::{self, MSG_PEEK, MSG_REFUSED, MSG_WAITALL};
use super::{Opened, destination, error_of_denied, failed, put_name, too_short};
use crate::cases::Ws2_32Case;
use crate::inet::{Endpoint, Transport};
use crate::socket::Family;
use crate::winsock::Denied;
use crate::winsock::datagram::{Front, LARGEST};

/// MSG_OOB。
const MSG_OOB: u32 = 1;
/// MSG_DONTROUTE。
const MSG_DONTROUTE: u32 = 4;

blocking!(
    /// `sendto(ソケット, 内容, 長さ, 旗, 宛先, 宛先の長さ)`。
    SendTo, (SocketHandle, Va, DataLength, Flags, Va, DataLength), send_to
);
blocking!(
    /// `recvfrom(ソケット, 入れ物, 長さ, 旗, 番地, 長さの入れ物)`。
    RecvFrom, (SocketHandle, Va, DataLength, Flags, Va, Va), recv_from
);

/// 送りの引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Sending {
    /// 中身の番地。
    pub(super) data: Va,
    /// 中身の長さ。
    pub(super) length: DataLength,
    /// 旗。
    pub(super) flags: Flags,
}

/// 受けの引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Receiving {
    /// 入れ物の番地。
    pub(super) data: Va,
    /// 入れ物の長さ。
    pub(super) length: DataLength,
    /// 旗。
    pub(super) flags: Flags,
    /// 送り手の番地の入れ物と、その長さの入れ物。書かないなら番地が 0。
    pub(super) name: (Va, Va),
}

/// UDP の受けを一度試した引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Attempt {
    /// 入れ物の番地。
    pub(super) data: Va,
    /// 入れ物の長さ。
    pub(super) len: u32,
    /// MSG_PEEK。
    pub(super) keep: bool,
    /// 送り手の番地の入れ物と、その長さの入れ物。
    pub(super) name: (Va, Va),
}

/// 長さが usize に収まらない。
fn too_long() -> Halt {
    Halt::Broken(Broken::State("伝文の長さ"))
}

fn send_to(state: &mut Blocking<'_>, (socket, data, length, flags, to, to_length): (SocketHandle, Va, DataLength, Flags, Va, DataLength)) -> Result<Flow, Halt> {
    let Opened { key, transport, family } = match state.winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(Step::Done(failed(error))),
    };
    let sending = Sending { data, length, flags };
    if transport == Transport::Stream {
        return stream::send_stream(state, (socket, key), sending);
    }
    let to = if to.get() == 0 {
        None
    } else {
        if family == Family::Inet6 {
            return Err(Halt::Refused(Ws2_32Case::UnmeasuredInet6Name.into()));
        }
        match destination(&mut state.guest, (to, to_length.0))? {
            Ok(to) => Some(to),
            Err(error) => return Ok(Step::Done(failed(error))),
        }
    };
    send(state, key, sending, to)
}

/// UDP のソケットの送り。`to` が `None` なら `connect` の相手へ。
pub(super) fn send(state: &mut Blocking<'_>, key: SocketKey, sending: Sending, to: Option<Endpoint>) -> Result<Flow, Halt> {
    let Sending { data, length, flags } = sending;
    match flags.0 {
        0 | MSG_DONTROUTE => {}
        MSG_OOB | MSG_REFUSED => return Ok(Step::Done(failed(WinError::WSA_OPERATION_NOT_SUPPORTED))),
        _ => return Err(Halt::Refused(Ws2_32Case::UnmeasuredTransferFlags.into())),
    }
    if length.0.cast_signed() < 0 || (data.get() == 0 && length.0 != 0) {
        return Ok(Step::Done(failed(WinError::WSA_FAULT)));
    }
    // 一つの伝文より長ければ表が断るので、断るのに足りる分だけ読む。
    let read = usize::try_from(length.0).map_err(|_| too_long())?.min(LARGEST.saturating_add(1));
    let bytes = refuse_fault(state.guest.read_vec(data, read), Ws2_32Case::SocketBadPointer)?;
    let owner = state.winsock.owner(key);
    Ok(match state.winsock.machine.datagram_send(owner, to, &bytes) {
        Ok(_) => told_after(Answer::fail(WinError::SUCCESS, length.0), true),
        Err(denied) => Step::Done(failed(error_of_denied(denied))),
    })
}

fn recv_from(state: &mut Blocking<'_>, (socket, data, length, flags, name, name_length): (SocketHandle, Va, DataLength, Flags, Va, Va)) -> Result<Flow, Halt> {
    let Opened { key, transport, .. } = match state.winsock.opened(socket.0)? {
        Ok(opened) => opened,
        Err(error) => return Ok(Step::Done(failed(error))),
    };
    let receiving = Receiving { data, length, flags, name: (name, name_length) };
    if transport == Transport::Stream {
        let owner = state.winsock.owner(key);
        if state.winsock.machine.name(owner).is_none() {
            return Ok(Step::Done(failed(WinError::WSA_INVALID)));
        }
        return stream::receive_stream(state, (socket, key), receiving);
    }
    receive(state, (socket, key), receiving)
}

/// UDP のソケットの受け。
pub(super) fn receive(state: &mut Blocking<'_>, (socket, key): (SocketHandle, SocketKey), receiving: Receiving) -> Result<Flow, Halt> {
    let Receiving { data, length, flags, name } = receiving;
    let keep = match flags.0 {
        0 => false,
        MSG_PEEK => true,
        MSG_OOB | MSG_WAITALL | MSG_REFUSED => return Ok(Step::Done(failed(WinError::WSA_OPERATION_NOT_SUPPORTED))),
        _ => return Err(Halt::Refused(Ws2_32Case::UnmeasuredTransferFlags.into())),
    };
    if length.0.cast_signed() < 0 {
        return Ok(Step::Done(failed(WinError::WSA_FAULT)));
    }
    state.run(Waiting { socket: socket.0, key, call: Call::ReceiveFrom { data, len: length.0, keep, name: name.0, name_length: name.1 } })
}

/// UDP の受けを一度試す。
pub(super) fn receiving(state: &mut Blocking<'_>, key: SocketKey, attempt: Attempt) -> Result<Tried, Halt> {
    let Attempt { data, len, keep, name } = attempt;
    let owner = state.winsock.owner(key);
    let front = match state.winsock.machine.datagram_front(owner) {
        Ok(Front::Data { from, bytes }) => Ok((from, Some(bytes.to_vec()))),
        Ok(Front::Failed { to }) => Ok((to, None)),
        Err(denied) => Err(denied),
    };
    let (from, bytes) = match front {
        Ok(front) => front,
        Err(Denied::WouldBlock) if !state.nonblocking(key)? => return Ok(Tried::wait(Call::ReceiveFrom { data, len, keep, name: name.0, name_length: name.1 })),
        Err(denied) => return Ok(Tried::done(failed(error_of_denied(denied)))),
    };
    let (out, out_length) = name;
    if out.get() != 0 && (out_length.get() == 0 || too_short(&mut state.guest, out_length)?) {
        return Ok(Tried::done(failed(WinError::WSA_FAULT)));
    }
    let room = usize::try_from(len).map_err(|_| too_long())?;
    let taken = match &bytes {
        Some(bytes) => bytes.len().min(room),
        None => 0,
    };
    if let Some(part) = bytes.as_ref().and_then(|bytes| bytes.get(..taken))
        && !part.is_empty()
    {
        if data.get() == 0 {
            return Err(Halt::Refused(Ws2_32Case::SocketBadPointer.into()));
        }
        refuse_fault(state.guest.write(data, part), Ws2_32Case::SocketBadPointer)?;
    }
    if out.get() != 0 {
        put_name(&mut state.guest, name, from)?;
    }
    if !keep {
        state.winsock.machine.datagram_consume(owner);
    }
    let answer = match bytes {
        None => failed(WinError::WSA_CONNECTION_RESET),
        Some(bytes) if bytes.len() > taken => failed(WinError::WSA_MESSAGE_SIZE),
        Some(_) => Answer::fail(WinError::SUCCESS, u32::try_from(taken).map_err(|_| too_long())?),
    };
    Ok(Tried { outcome: Outcome::Done(answer), changed: !keep })
}
