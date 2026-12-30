//! つながったソケットの送受信と、止める・相手を聞く。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{DataLength, Flags, Number, SocketHandle};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::SocketKey;
use sake::win::state;
use sake_net_core::inet::Transport;
use sake_net_core::winsock::stream::{Filling, How, LARGEST};
use sake_net_core::winsock::Denied;
use crate::ws2_32::Ws2_32;
use crate::ws2_32::shared::{find, opened, owner, write_name};
use sake_net_core::sockets::{Opened, SOCKET_ERROR, error_of_denied as error_of};
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::datagram::{self, Receiving, Sending};
use crate::ws2_32::waits::{self, Call, Step, Waiting};
use super::{MSG_PEEK, MSG_REFUSED, MSG_WAITALL, failed, nonblocking, succeeded};

/// `send(ソケット, 内容, 長さ, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない旗、読めない内容、TCP の 16 MiB を超える長さは `Unsupported`。最後のエラーを書けなければ End
/// - 後: UDP は `connect` の相手へ一つの伝文を送る @test(sake::guests winudp::the_default_host_matches_windows)。TCP は NULL の内容か負の長さが WSAEFAULT で、相手の読み残しが 128 KiB より少なければ丸ごと送って長さを返し、他は待つ (待たないソケットは WSAEWOULDBLOCK) @test(sake::guests winstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn send(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, data, length, flags): (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End> {
    let Opened { key, transport, family: _ } = match opened(ctx, "send", socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let sending = Sending { data, length, flags };
    match transport {
        Transport::Stream => send_stream(ctx, (socket, key), sending),
        Transport::Datagram => datagram::send(ctx, key, sending, None),
    }
}

/// TCP のソケットの送り。
pub(crate) fn send_stream(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, key): (SocketHandle, SocketKey), sending: Sending) -> Result<Reply, End> {
    const API: &str = "send";
    let Sending { data, length, flags } = sending;
    if flags.0 != 0 {
        return Err(unsupported(API, Ws2_32Case::UnmeasuredTransferFlags));
    }
    if length.0.cast_signed() < 0 || (data.get() == 0 && length.0 != 0) {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    if length.0 > LARGEST {
        return Err(unsupported(API, Ws2_32Case::SendTooLarge));
    }
    waits::run(ctx, Waiting { socket: socket.0, key, call: Call::Send { data, len: length.0 } })
}

/// 送りを一度試す。
pub(super) fn sending(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, (data, len): (Va, u32)) -> Result<Step, End> {
    const API: &str = "send";
    let mut bytes = vec![0; usize::try_from(len).map_err(|_| state("送る長さ"))?];
    if len != 0 {
        let process = ctx.core().process;
        abi::read_into(process, ctx.env(), data, &mut bytes).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    }
    let owner = owner(ctx, key);
    match ctx.beside().dll_mut().machine.send(owner, &bytes) {
        Ok(_) => {
            waits::changed(ctx)?;
            succeeded(ctx, len)
        }
        Err(denied) => {
            if denied == Denied::WouldBlock && !nonblocking(ctx, key)? {
                return Ok(Step::Wait(Call::Send { data, len }));
            }
            failed(ctx, error_of(denied))
        }
    }
}

/// `recv(ソケット, 入れ物, 長さ, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない旗、TCP の NULL の入れ物と負の長さと待たないソケットの MSG_WAITALL は `Unsupported`。最後のエラーを書けなければ End
/// - 後: UDP は番地を書かない `recvfrom` @test(sake::guests winudprules::the_default_host_matches_windows)。TCP は届いた内容を返し、相手が終えて読み切れば 0。無ければ待つ (待たないソケットは WSAEWOULDBLOCK) @test(sake::guests winstream::the_default_host_matches_windows) @test(sake::guests winwait::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn recv(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, data, length, flags): (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End> {
    let Opened { key, transport, family: _ } = match opened(ctx, "recv", socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let receiving = Receiving { data, length, flags, name: (Va::new(0), Va::new(0)) };
    match transport {
        Transport::Stream => receive_stream(ctx, (socket, key), receiving),
        Transport::Datagram => datagram::receive(ctx, (socket, key), receiving),
    }
}

/// TCP のソケットの受け。番地は書かない。
pub(crate) fn receive_stream(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, key): (SocketHandle, SocketKey), receiving: Receiving) -> Result<Reply, End> {
    const API: &str = "recv";
    let Receiving { data, length, flags, name: _ } = receiving;
    let (keep, all) = match flags.0 {
        0 => (false, false),
        MSG_PEEK => (true, false),
        MSG_WAITALL if !nonblocking(ctx, key)? => (false, true),
        MSG_REFUSED => return ctx.fail(WinError::WSA_OPERATION_NOT_SUPPORTED, SOCKET_ERROR),
        _ => return Err(unsupported(API, Ws2_32Case::UnmeasuredTransferFlags)),
    };
    if length.0.cast_signed() < 0 || (data.get() == 0 && length.0 != 0) {
        return Err(unsupported(API, Ws2_32Case::SocketBadPointer));
    }
    waits::run(ctx, Waiting { socket: socket.0, key, call: Call::Receive { data, filling: Filling::new(length.0, all), keep } })
}

/// 受けを一度試す。
pub(super) fn receiving(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, data: Va, (filling, keep): (Filling, bool)) -> Result<Step, End> {
    const API: &str = "recv";
    let mut bytes = vec![0; usize::try_from(filling.room()).map_err(|_| state("受ける長さ"))?];
    let owner = owner(ctx, key);
    let again = Call::Receive { data, filling, keep };
    match ctx.beside().dll_mut().machine.receive(owner, &mut bytes, keep) {
        Ok(count) => {
            let part = bytes.get(..count).ok_or(state("受けた長さ"))?;
            if count != 0 {
                let process = ctx.core().process;
                abi::write_bytes(process, ctx.env(), Va::new(filling.at(data.get())), part).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
                if !keep {
                    waits::changed(ctx)?;
                }
            }
            let count = u32::try_from(count).map_err(|_| state("受けた長さ"))?;
            let filled = filling.took(count);
            if filled.wants_more(count) { Ok(Step::Wait(Call::Receive { data, filling: filled, keep })) } else { succeeded(ctx, filled.got()) }
        }
        Err(denied) => {
            if denied == Denied::WouldBlock && !nonblocking(ctx, key)? {
                Ok(Step::Wait(again))
            } else if filling.got() != 0 {
                succeeded(ctx, filling.got())
            } else {
                failed(ctx, error_of(denied))
            }
        }
    }
}

/// `shutdown(ソケット, 向き)`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ End
/// - 後: 2 より大きい向きは WSAEINVAL。UDP は向きを閉じて 0 @test(sake::guests winudprules::the_default_host_matches_windows)。TCP はつながっていなければ WSAENOTCONN、他は向きを閉じて 0 @test(sake::guests winstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Number)) -> Result<Reply, End>)]
pub(super) fn shutdown(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, how): (SocketHandle, Number)) -> Result<Reply, End> {
    let Opened { key, transport, family: _ } = match opened(ctx, "shutdown", socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let Some(how) = How::of(how.0) else { return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR) };
    let owner = owner(ctx, key);
    match transport {
        Transport::Datagram => ctx.beside().dll_mut().machine.datagram_shutdown(owner, how),
        Transport::Stream => {
            if let Err(denied) = ctx.beside().dll_mut().machine.shutdown(owner, how) {
                return ctx.fail(error_of(denied), SOCKET_ERROR);
            }
        }
    }
    waits::changed(ctx)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// `getpeername(ソケット, 番地, 長さの入れ物)`。
///
/// # 契約
/// - 拒む: 読めないか書けない引数は `Unsupported`。最後のエラーを書けなければ End
/// - 後: つながっていなければ WSAENOTCONN。他は相手の番地を [`write_name`] で書く @test(sake::guests winstream::the_default_host_matches_windows) @test(sake::guests sockopen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, Va)) -> Result<Reply, End>)]
pub(super) fn getpeername(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, name, length): (SocketHandle, Va, Va)) -> Result<Reply, End> {
    let key = match find(ctx, "getpeername", socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let owner = owner(ctx, key);
    let Some(remote) = ctx.beside().dll().machine.remote(owner) else { return ctx.fail(WinError::WSA_NOT_CONNECTED, SOCKET_ERROR) };
    write_name(ctx, "getpeername", (name, length), remote)
}
