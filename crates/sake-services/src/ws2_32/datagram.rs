//! UDP のソケットの送受 (ws2_32 の `sendto`・`recvfrom` と、UDP の `send`・`recv`)。
//!
//! 届け方の規則は `sake-net-core` の `winsock::datagram` で、ここはゲストの引数を読み、答えを書き戻す。Windows 実機
//! (guest/winudp.golden・winudprules.golden) で測った、引数の扱い:
//! - 読めない内容と負の長さと 16 に足りない宛先は WSAEFAULT。宛先が NULL なら `connect` の相手へ送る。
//! - 送る旗は MSG_DONTROUTE だけ、受ける旗は MSG_PEEK だけを受け付け、測った他の旗は WSAEOPNOTSUPP。
//! - 受けは、伝文より入れ物が小さければ入る分を書いて WSAEMSGSIZE で、残りは捨てる。番地の入れ物が 16 に足りなければ
//!   WSAEFAULT で、伝文は残る。
//! - TCP のソケットの `sendto` は宛先を見ない `send`、`recvfrom` は番地を書かない `recv` で、番地を持たなければ
//!   WSAEINVAL。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags, SocketHandle};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::SocketKey;
use sake::win::state;
use sake_net_core::inet::{Endpoint, Transport};
use sake_net_core::socket::Family;
use sake_net_core::winsock::datagram::{Front, LARGEST};
use sake_net_core::winsock::Denied;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::bound::{Opened, destination, error_of, opened, owner, put_name, too_short};
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::connected::{self, MSG_PEEK, MSG_REFUSED, MSG_WAITALL, failed, nonblocking, succeeded};
use crate::ws2_32::socket::SOCKET_ERROR;
use crate::ws2_32::waits::{self, Call, Step, Waiting};

/// 番地を指す送受の関数。
pub static APIS: [Api; 2] = [
    api!(Ws2_32, "recvfrom", recvfrom),
    api!(Ws2_32, "sendto", sendto),
];

/// MSG_OOB。
const MSG_OOB: u32 = 1;
/// MSG_DONTROUTE。
const MSG_DONTROUTE: u32 = 4;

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

/// `sendto(ソケット, 内容, 長さ, 旗, 宛先, 宛先の長さ)`。
///
/// # 契約
/// - 拒む: AF_INET6 の UDP のソケット、測っていない旗、読めない内容と宛先は `Unsupported`。最後のエラーを書けなければ End
/// - 後: モジュールの説明の規則で送って長さを返す @test(sake::guests winudp::the_default_host_matches_windows) @test(sake::guests winudprules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送った後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength, Flags, Va, DataLength)) -> Result<Reply, End>)]
fn sendto(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, data, length, flags, to, to_length): (SocketHandle, Va, DataLength, Flags, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "sendto";
    let Opened { key, transport, family } = match opened(ctx, API, socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let sending = Sending { data, length, flags };
    if transport == Transport::Stream {
        return connected::send_stream(ctx, (socket, key), sending);
    }
    let to = if to.get() == 0 {
        None
    } else {
        if family == Family::Inet6 {
            return Err(unsupported(API, Ws2_32Case::UnmeasuredInet6Name));
        }
        match destination(ctx, API, (to, to_length))? {
            Ok(to) => Some(to),
            Err(error) => return ctx.fail(error, SOCKET_ERROR),
        }
    };
    send(ctx, key, sending, to)
}

/// UDP のソケットの送り。`to` が `None` なら `connect` の相手へ。
pub(super) fn send(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, sending: Sending, to: Option<Endpoint>) -> Result<Reply, End> {
    const API: &str = "sendto";
    let Sending { data, length, flags } = sending;
    match flags.0 {
        0 | MSG_DONTROUTE => {}
        MSG_OOB | MSG_REFUSED => return ctx.fail(WinError::WSA_OPERATION_NOT_SUPPORTED, SOCKET_ERROR),
        _ => return Err(unsupported(API, Ws2_32Case::UnmeasuredTransferFlags)),
    }
    if length.0.cast_signed() < 0 || (data.get() == 0 && length.0 != 0) {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    // 一つの伝文より長ければ表が断るので、断るのに足りる分だけ読む。
    let read = usize::try_from(length.0).map_err(|_| state("送る長さ"))?.min(LARGEST.saturating_add(1));
    let mut bytes = vec![0; read];
    if read != 0 {
        let process = ctx.core().process;
        abi::read_into(process, ctx.env(), data, &mut bytes).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    }
    let owner = owner(ctx, key);
    match ctx.beside().dll_mut().machine.datagram_send(owner, to, &bytes) {
        Ok(_) => {
            waits::changed(ctx)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(length.0))
        }
        Err(denied) => ctx.fail(error_of(denied), SOCKET_ERROR),
    }
}

/// `recvfrom(ソケット, 入れ物, 長さ, 旗, 番地, 長さの入れ物)`。
///
/// # 契約
/// - 拒む: 測っていない旗、書けない引数は `Unsupported`。最後のエラーを書けなければ End
/// - 後: モジュールの説明の規則で受ける。何も無ければ待ち、待たないソケットは WSAEWOULDBLOCK @test(sake::guests winudp::the_default_host_matches_windows) @test(sake::guests winudprules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 内容を書いた後で番地か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn recvfrom(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, data, length, flags, name, name_length): (SocketHandle, Va, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "recvfrom";
    let Opened { key, transport, family: _ } = match opened(ctx, API, socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    if transport == Transport::Stream {
        let owner = owner(ctx, key);
        if ctx.beside().dll().machine.name(owner).is_none() {
            return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR);
        }
        return connected::receive_stream(ctx, (socket, key), Receiving { data, length, flags, name: (name, name_length) });
    }
    receive(ctx, (socket, key), Receiving { data, length, flags, name: (name, name_length) })
}

/// UDP のソケットの受け。
pub(super) fn receive(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, key): (SocketHandle, SocketKey), receiving: Receiving) -> Result<Reply, End> {
    const API: &str = "recvfrom";
    let Receiving { data, length, flags, name } = receiving;
    let keep = match flags.0 {
        0 => false,
        MSG_PEEK => true,
        MSG_OOB | MSG_WAITALL | MSG_REFUSED => return ctx.fail(WinError::WSA_OPERATION_NOT_SUPPORTED, SOCKET_ERROR),
        _ => return Err(unsupported(API, Ws2_32Case::UnmeasuredTransferFlags)),
    };
    if length.0.cast_signed() < 0 {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    waits::run(ctx, Waiting { socket: socket.0, key, call: Call::ReceiveFrom { data, len: length.0, keep, name: name.0, name_length: name.1 } })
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

/// UDP の受けを一度試す。
pub(super) fn receiving(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, attempt: Attempt) -> Result<Step, End> {
    const API: &str = "recvfrom";
    let Attempt { data, len, keep, name } = attempt;
    let owner = owner(ctx, key);
    let front = match ctx.beside().dll().machine.datagram_front(owner) {
        Ok(Front::Data { from, bytes }) => Ok((from, Some(bytes.to_vec()))),
        Ok(Front::Failed { to }) => Ok((to, None)),
        Err(denied) => Err(denied),
    };
    let (from, bytes) = match front {
        Ok(front) => front,
        Err(Denied::WouldBlock) if !nonblocking(ctx, key)? => return Ok(Step::Wait(Call::ReceiveFrom { data, len, keep, name: name.0, name_length: name.1 })),
        Err(denied) => return failed(ctx, error_of(denied)),
    };
    let (out, out_length) = name;
    if out.get() != 0 && (out_length.get() == 0 || too_short(ctx, API, out_length)?) {
        return failed(ctx, WinError::WSA_FAULT);
    }
    let room = usize::try_from(len).map_err(|_| state("受ける長さ"))?;
    let taken = match &bytes {
        Some(bytes) => bytes.len().min(room),
        None => 0,
    };
    if let Some(part) = bytes.as_ref().and_then(|bytes| bytes.get(..taken))
        && !part.is_empty()
    {
        if data.get() == 0 {
            return Err(unsupported(API, Ws2_32Case::SocketBadPointer));
        }
        let process = ctx.core().process;
        abi::write_bytes(process, ctx.env(), data, part).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    }
    if out.get() != 0 {
        put_name(ctx, API, name, from)?;
    }
    if !keep {
        ctx.beside().dll_mut().machine.datagram_consume(owner);
        waits::changed(ctx)?;
    }
    match bytes {
        None => failed(ctx, WinError::WSA_CONNECTION_RESET),
        Some(bytes) if bytes.len() > taken => failed(ctx, WinError::WSA_MESSAGE_SIZE),
        Some(_) => succeeded(ctx, u32::try_from(taken).map_err(|_| state("受けた長さ"))?),
    }
}
