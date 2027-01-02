//! `WSASend`・`WSARecv`・`WSASendTo`・`WSARecvFrom` の、重ねた入出力を使わない呼び方。Windows 実機 (guest/wsasend.golden) で
//! 測った順は、ソケット、入れ物の並び (数が 0 か NULL は WSAEINVAL)、旗。数の置き場が NULL なら、送り受けた後で WSAEFAULT。

use sake_kernel32_core::handles::SocketKey;
use sake_winapi::args::{DataLength, Flags, Number, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::{Halt, Step, refuse_fault};
use sake_winapi::word::Word;

use super::blocking::{Blocking, Flow, blocking};
use super::pieces::{Piece, Pieces, Report};
use super::waiting::{Call, Waiting};
use super::{Opened, datagram, failed, stream};
use crate::cases::Ws2_32Case;
use crate::inet::Transport;
use crate::socket::transfer::{Incoming, Outgoing, Receiver, Taking, incoming, outgoing};
use crate::winsock::stream::Filling;

/// 一度の呼び出しで受ける入れ物の数の上限 (それより多いのは扱わない)。
const MOST: u32 = 1024;

blocking!(
    /// `WSASend(ソケット, 並び, 数, 送った数, 旗, 重ねた入出力, 完了の関数)`。
    WsaSend, (SocketHandle, Ptr, Number, Va, Flags, Ptr, Ptr), wsa_send
);
blocking!(
    /// `WSARecv(ソケット, 並び, 数, 受けた数, 旗の置き場, 重ねた入出力, 完了の関数)`。
    WsaRecv, (SocketHandle, Ptr, Number, Va, Va, Ptr, Ptr), wsa_recv
);
blocking!(
    /// `WSASendTo(ソケット, 並び, 数, 送った数, 旗, 宛先, 宛先の長さ, 重ねた入出力, 完了の関数)`。
    WsaSendTo, (SocketHandle, Ptr, Number, Va, Flags, Va, DataLength, Ptr, Ptr), wsa_send_to
);
blocking!(
    /// `WSARecvFrom(ソケット, 並び, 数, 受けた数, 旗の置き場, 番地, 長さの置き場, 重ねた入出力, 完了の関数)`。
    WsaRecvFrom, (SocketHandle, Ptr, Number, Va, Va, Va, Va, Ptr, Ptr), wsa_recv_from
);

/// 呼んだプログラムの WSABUF の並び (長さと番地。x64 は 16 バイトで番地は 8 バイト目)。
fn listed(state: &mut Blocking<'_>, (list, count): (Ptr, u32), width: Word) -> Result<Option<Pieces>, Halt> {
    let list = list.near().ok_or(Halt::Refused(Ws2_32Case::SocketBadPointer.into()))?;
    if list.get() == 0 || count == 0 {
        return Ok(None);
    }
    if count > MOST {
        return Err(Halt::Refused(Ws2_32Case::TooManyBuffers.into()));
    }
    let size = width.size();
    let mut pieces = Vec::new();
    for at in 0..count {
        let entry = list.get().wrapping_add(at.wrapping_mul(size.wrapping_mul(2)));
        let len = refuse_fault(state.guest.read::<4>(Va::new(entry)), Ws2_32Case::SocketBadPointer)?;
        let buffer = refuse_fault(state.guest.read::<4>(Va::new(entry.wrapping_add(size))), Ws2_32Case::SocketBadPointer)?;
        if width.is_wide() && refuse_fault(state.guest.read::<4>(Va::new(entry.wrapping_add(12))), Ws2_32Case::SocketBadPointer)? != [0; 4] {
            return Err(Halt::Refused(Ws2_32Case::SocketBadPointer.into()));
        }
        pieces.push(Piece { at: Va::new(u32::from_le_bytes(buffer)), len: u32::from_le_bytes(len) });
    }
    Ok(Some(Pieces::Many(pieces)))
}

fn synchronous(overlapped: Ptr, routine: Ptr) -> Result<(), Halt> {
    if overlapped != Ptr::new(0) || routine != Ptr::new(0) {
        return Err(Halt::Refused(Ws2_32Case::OverlappedTransfer.into()));
    }
    Ok(())
}

/// 送りの旗。`Ok(Some)` は終わりの答え。
fn checked_send(transport: Transport, flags: Flags) -> Result<Option<Flow>, Halt> {
    match outgoing(flags.0, transport) {
        Outgoing::Send => Ok(None),
        Outgoing::NotSupported => Ok(Some(Step::Done(failed(WinError::WSA_OPERATION_NOT_SUPPORTED)))),
        Outgoing::Unmeasured => Err(Halt::Refused(Ws2_32Case::UnmeasuredTransferFlags.into())),
    }
}

/// 送りの引数。
struct Outbound {
    list: Ptr,
    count: u32,
    sent: Va,
    flags: Flags,
    to: (Va, u32),
}

/// 送りの二つの関数の共通の手順。
fn send_out(state: &mut Blocking<'_>, socket: SocketHandle, out: &Outbound, width: Word) -> Result<Flow, Halt> {
    state.with_opened(socket, |state, Opened { key, transport, family }| {
        let Some(pieces) = listed(state, (out.list, out.count), width)? else { return Ok(Step::Done(failed(WinError::WSA_INVALID))) };
        if let Some(done) = checked_send(transport, out.flags)? {
            return Ok(done);
        }
        if pieces.broken() {
            return Ok(Step::Done(failed(WinError::WSA_FAULT)));
        }
        let report = Report::Written { count: out.sent, flags: Va::new(0) };
        if transport == Transport::Stream {
            return stream::send_pieces(state, (socket, key), (pieces, report));
        }
        let (to, to_length) = out.to;
        let to = if to.get() == 0 {
            None
        } else {
            match state.inet_destination(family, (to, to_length))? {
                Ok(to) => Some(to),
                Err(error) => return Ok(Step::Done(failed(error))),
            }
        };
        datagram::send_pieces(state, key, (&pieces, report), to)
    })
}

fn wsa_send(state: &mut Blocking<'_>, (socket, list, count, sent, flags, overlapped, routine): (SocketHandle, Ptr, Number, Va, Flags, Ptr, Ptr)) -> Result<Flow, Halt> {
    synchronous(overlapped, routine)?;
    let width = state.word;
    send_out(state, socket, &Outbound { list, count: count.0, sent, flags, to: (Va::new(0), 0) }, width)
}

type SendToArguments = (SocketHandle, Ptr, Number, Va, Flags, Va, DataLength, Ptr, Ptr);

fn wsa_send_to(state: &mut Blocking<'_>, (socket, list, count, sent, flags, to, to_length, overlapped, routine): SendToArguments) -> Result<Flow, Halt> {
    synchronous(overlapped, routine)?;
    let width = state.word;
    send_out(state, socket, &Outbound { list, count: count.0, sent, flags, to: (to, to_length.0) }, width)
}

/// 受けの引数。
struct Inbound {
    list: Ptr,
    count: u32,
    received: Va,
    flags: Va,
    name: (Va, Va),
}

/// 受けの二つの関数の共通の手順。`named` は `WSARecvFrom`。
fn receive_in(state: &mut Blocking<'_>, socket: SocketHandle, inbound: &Inbound, named: bool) -> Result<Flow, Halt> {
    let width = state.word;
    state.with_opened(socket, |state, Opened { key, transport, .. }| {
        let Some(pieces) = listed(state, (inbound.list, inbound.count), width)? else { return Ok(Step::Done(failed(WinError::WSA_INVALID))) };
        if inbound.flags.get() == 0 {
            return Ok(Step::Done(failed(WinError::WSA_FAULT)));
        }
        let flags = u32::from_le_bytes(refuse_fault(state.guest.read::<4>(inbound.flags), Ws2_32Case::SocketBadPointer)?);
        let receiver = match transport {
            Transport::Datagram => Receiver::Datagram,
            Transport::Stream if state.nonblocking(key)? => Receiver::Polling,
            Transport::Stream => Receiver::Waiting,
        };
        let taking = match incoming(flags, receiver) {
            Incoming::Take(taking) => taking,
            Incoming::NotSupported { clears } => {
                if clears {
                    refuse_fault(state.guest.write(inbound.flags, &[0; 4]), Ws2_32Case::SocketBadPointer)?;
                }
                return Ok(Step::Done(failed(WinError::WSA_OPERATION_NOT_SUPPORTED)));
            }
            Incoming::Unmeasured => return Err(Halt::Refused(Ws2_32Case::UnmeasuredTransferFlags.into())),
        };
        let report = Report::Written { count: inbound.received, flags: inbound.flags };
        let call = received(state, (key, transport), (pieces, report), (taking, inbound.name), named)?;
        match call {
            Ok(call) => state.run(Waiting { socket: socket.0, key, call }),
            Err(error) => Ok(Step::Done(failed(error))),
        }
    })
}

/// 受けの続き。TCP の `WSARecvFrom` は番地を持たなければ WSAEINVAL で、番地を書かない。
fn received(
    state: &Blocking<'_>,
    (key, transport): (SocketKey, Transport),
    (pieces, report): (Pieces, Report),
    (taking, (name, name_length)): (Taking, (Va, Va)),
    named: bool,
) -> Result<Result<Call, WinError>, Halt> {
    if transport == Transport::Datagram {
        let keep = taking == Taking::Peek;
        return Ok(Ok(Call::ReceiveFrom { pieces, keep, name, name_length, report }));
    }
    let owner = state.winsock.owner(key);
    if named && state.winsock.machine.name(owner).is_none() {
        return Ok(Err(WinError::WSA_INVALID));
    }
    let filling = Filling::new(pieces.total(), taking == Taking::All);
    Ok(Ok(Call::Receive { pieces, filling, keep: taking == Taking::Peek, report }))
}

fn wsa_recv(state: &mut Blocking<'_>, (socket, list, count, received, flags, overlapped, routine): (SocketHandle, Ptr, Number, Va, Va, Ptr, Ptr)) -> Result<Flow, Halt> {
    synchronous(overlapped, routine)?;
    receive_in(state, socket, &Inbound { list, count: count.0, received, flags, name: (Va::new(0), Va::new(0)) }, false)
}

type RecvFromArguments = (SocketHandle, Ptr, Number, Va, Va, Va, Va, Ptr, Ptr);

fn wsa_recv_from(state: &mut Blocking<'_>, (socket, list, count, received, flags, from, from_length, overlapped, routine): RecvFromArguments) -> Result<Flow, Halt> {
    synchronous(overlapped, routine)?;
    receive_in(state, socket, &Inbound { list, count: count.0, received, flags, name: (from, from_length) }, true)
}
