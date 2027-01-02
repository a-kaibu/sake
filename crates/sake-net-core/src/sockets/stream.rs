//! つながったソケットの `send` と `recv` (TCP) と、UDP の `send`・`recv` への振り分け。Windows 実機 (guest/winstream.golden・
//! winwait.golden) で測った: NULL の内容か負の長さの send は WSAEFAULT。recv の旗は MSG_PEEK と MSG_WAITALL で、他の測った旗は
//! WSAEOPNOTSUPP。

use sake_core::end::Broken;
use sake_kernel32_core::handles::SocketKey;
use sake_winapi::args::{DataLength, Flags, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::blocking::{Blocking, Flow, Outcome, Tried, bad_buffer, blocking};
use super::waiting::{Call, Waiting};
use super::pieces::{Pieces, Report};
use super::datagram::{self, Receiving, Sending};
use super::{Opened, error_of_denied, failed};
use crate::cases::Ws2_32Case;
use crate::inet::Transport;
use crate::winsock::Denied;
use crate::winsock::stream::{Filling, LARGEST};

/// MSG_PEEK。
pub const MSG_PEEK: u32 = 2;
/// MSG_WAITALL。
pub const MSG_WAITALL: u32 = 8;
/// 実機が WSAEOPNOTSUPP で断った旗。
pub const MSG_REFUSED: u32 = 0x1000;

blocking!(
    /// `send(ソケット, 内容, 長さ, 旗)`。
    Send, (SocketHandle, Va, DataLength, Flags), send
);
blocking!(
    /// `recv(ソケット, 入れ物, 長さ, 旗)`。
    Recv, (SocketHandle, Va, DataLength, Flags), recv
);

/// 長さの数にならない数。
fn length(count: usize) -> Result<u32, Halt> {
    u32::try_from(count).map_err(|_| Halt::Broken(Broken::State("受けた長さ")))
}

fn send(state: &mut Blocking<'_>, (socket, data, len, flags): (SocketHandle, Va, DataLength, Flags)) -> Result<Flow, Halt> {
    let sending = Sending { data, length: len, flags };
    state.with_opened(socket, |state, Opened { key, transport, .. }| match transport {
        Transport::Stream => send_stream(state, (socket, key), sending),
        Transport::Datagram => datagram::send(state, key, sending, None),
    })
}

/// TCP のソケットの送り。
pub(super) fn send_stream(state: &mut Blocking<'_>, (socket, key): (SocketHandle, SocketKey), sending: Sending) -> Result<Flow, Halt> {
    let Sending { data, length, flags } = sending;
    if flags.0 != 0 {
        return Err(Halt::Refused(Ws2_32Case::UnmeasuredTransferFlags.into()));
    }
    if bad_buffer(data, length.0) {
        return Ok(Step::Done(failed(WinError::WSA_FAULT)));
    }
    send_pieces(state, (socket, key), (Pieces::one(data, length.0), Report::Returned))
}

/// TCP のソケットへ、確かめた入れ物の中身を送る。
pub(super) fn send_pieces(state: &mut Blocking<'_>, (socket, key): (SocketHandle, SocketKey), (pieces, report): (Pieces, Report)) -> Result<Flow, Halt> {
    if pieces.total() > LARGEST {
        return Err(Halt::Refused(Ws2_32Case::SendTooLarge.into()));
    }
    state.run(Waiting { socket: socket.0, key, call: Call::Send { pieces, report } })
}

/// 送りを一度試す。
pub(super) fn sending(state: &mut Blocking<'_>, key: SocketKey, (pieces, report): (Pieces, Report)) -> Result<Tried, Halt> {
    let bytes = pieces.gather(&mut state.guest)?;
    let owner = state.winsock.owner(key);
    match state.winsock.machine.send(owner, &bytes) {
        Ok(_) => Ok(Tried::changing(report.finish(&mut state.guest, pieces.total())?)),
        Err(denied) => {
            if denied == Denied::WouldBlock {
                state.winsock.machine.event_blocked(owner);
                if !state.nonblocking(key)? {
                    return Ok(Tried::wait(Call::Send { pieces, report }));
                }
            }
            Ok(Tried::done(failed(error_of_denied(denied))))
        }
    }
}

fn recv(state: &mut Blocking<'_>, (socket, data, len, flags): (SocketHandle, Va, DataLength, Flags)) -> Result<Flow, Halt> {
    let receiving = Receiving { data, length: len, flags, name: (Va::new(0), Va::new(0)) };
    state.with_opened(socket, |state, Opened { key, transport, .. }| match transport {
        Transport::Stream => receive_stream(state, (socket, key), receiving),
        Transport::Datagram => datagram::receive(state, (socket, key), receiving),
    })
}

/// TCP のソケットの受け。番地は書かない。
pub(super) fn receive_stream(state: &mut Blocking<'_>, (socket, key): (SocketHandle, SocketKey), receiving: Receiving) -> Result<Flow, Halt> {
    let Receiving { data, length, flags, name: _ } = receiving;
    let (keep, all) = match flags.0 {
        0 => (false, false),
        MSG_PEEK => (true, false),
        MSG_WAITALL if !state.nonblocking(key)? => (false, true),
        MSG_REFUSED => return Ok(Step::Done(failed(WinError::WSA_OPERATION_NOT_SUPPORTED))),
        _ => return Err(Halt::Refused(Ws2_32Case::UnmeasuredTransferFlags.into())),
    };
    if bad_buffer(data, length.0) {
        return Err(Halt::Refused(Ws2_32Case::SocketBadPointer.into()));
    }
    let filling = Filling::new(length.0, all);
    state.run(Waiting { socket: socket.0, key, call: Call::Receive { pieces: Pieces::one(data, length.0), filling, keep, report: Report::Returned } })
}

/// 受けを一度試す。
pub(super) fn receiving(state: &mut Blocking<'_>, key: SocketKey, pieces: Pieces, (filling, keep, report): (Filling, bool, Report)) -> Result<Tried, Halt> {
    let room = usize::try_from(filling.room()).map_err(|_| Halt::Broken(Broken::State("受ける長さ")))?;
    let mut bytes = vec![0; room];
    let owner = state.winsock.owner(key);
    match state.winsock.machine.receive(owner, &mut bytes, keep) {
        Ok(count) => {
            let part = bytes.get(..count).ok_or(Halt::Broken(Broken::State("受けた長さ")))?;
            let changed = count != 0;
            state.winsock.machine.event_read(owner);
            pieces.scatter(&mut state.guest, filling.got(), part)?;
            let count = length(count)?;
            let filled = filling.took(count);
            let outcome = if filled.wants_more(count) {
                Outcome::Wait(Call::Receive { pieces, filling: filled, keep, report })
            } else {
                Outcome::Done(report.finish(&mut state.guest, filled.got())?)
            };
            Ok(Tried { outcome, changed })
        }
        Err(denied) => {
            if denied == Denied::WouldBlock && !state.nonblocking(key)? {
                Ok(Tried::wait(Call::Receive { pieces, filling, keep, report }))
            } else if filling.got() != 0 {
                Ok(Tried::done(report.finish(&mut state.guest, filling.got())?))
            } else {
                Ok(Tried::done(failed(error_of_denied(denied))))
            }
        }
    }
}
