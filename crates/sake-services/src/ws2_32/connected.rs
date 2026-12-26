//! つながるソケット (ws2_32 の `connect`・`accept`・`send`・`recv`・`shutdown`・`getpeername`)。UDP の送受は
//! [`datagram`] にある。
//!
//! 接続の規則は `sake-net-core` の `winsock::stream` で、ここはゲストの引数を読み、答えを書き戻す。Windows 実機
//! (guest/winstream.golden・winwait.golden) で測った、引数の扱い:
//! - NULL の内容か負の長さの send は WSAEFAULT。recv の旗は MSG_PEEK と MSG_WAITALL で、他の測った旗は WSAEOPNOTSUPP。
//! - 受け付けは、列が空なら引数を見ず、16 に足りない長さは WSAEFAULT で接続を列に残す。長さが NULL なら番地を書かない。
//! - 受け付けたソケットは、待ち受けの待たない設定を引き継ぐ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags, Number, SocketHandle};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, SocketKey};
use sake::win::state;
use sake_net_core::inet::Transport;
use sake_net_core::socket::Family;
use sake_net_core::winsock::stream::{Connected, Dial, Failure, Filling, How, LARGEST};
use sake_net_core::winsock::Denied;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::bound::{Opened, answered, destination, error_of, opened, owner, put_name, too_short, traits, write_name};
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::datagram::{self, Receiving, Sending};
use crate::ws2_32::selected;
use crate::ws2_32::socket::{SOCKET_ERROR, find};
use crate::ws2_32::waits::{self, Call, Step, Waiting};

/// つながったソケットの関数。
pub static APIS: [Api; 6] = [
    api!(Ws2_32, "accept", accept),
    api!(Ws2_32, "connect", connect),
    api!(Ws2_32, "getpeername", getpeername),
    api!(Ws2_32, "recv", recv),
    api!(Ws2_32, "send", send),
    api!(Ws2_32, "shutdown", shutdown),
];

/// MSG_PEEK。
pub(super) const MSG_PEEK: u32 = 2;
/// MSG_WAITALL。
pub(super) const MSG_WAITALL: u32 = 8;
/// 実機が WSAEOPNOTSUPP で断った旗。
pub(super) const MSG_REFUSED: u32 = 0x1000;

/// ソケット `key` が待たないソケットか。
pub(super) fn nonblocking(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey) -> Result<bool, End> {
    Ok(ctx.dll_mut().sockets.get_mut(key).ok_or(state("確かめたソケットの覚えが無い"))?.nonblocking)
}

/// 失敗 `error` の答え。
pub(super) fn failed(ctx: &mut Ctx<'_, '_, Ws2_32>, error: WinError) -> Result<Step, End> {
    Ok(Step::Done(ctx.fail(error, SOCKET_ERROR)?))
}

/// 成功して `value` を返す答え。
pub(super) fn succeeded(ctx: &mut Ctx<'_, '_, Ws2_32>, value: u32) -> Result<Step, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Step::Done(Reply::Return(value)))
}

/// つながらなかった理由 `failure` の Windows のエラー。
pub(super) const fn told(failure: Failure) -> WinError {
    match failure {
        Failure::Refused => WinError::WSA_CONNECTION_REFUSED,
        Failure::Unreachable => WinError::WSA_NETWORK_UNREACHABLE,
        Failure::NoAddress => WinError::WSA_ADDRESS_NOT_AVAILABLE,
        Failure::TimedOut => WinError::WSA_TIMED_OUT,
    }
}

/// 外へ頼んだ接続の成り行きを一度確かめる。
fn dialing(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey) -> Result<Step, End> {
    let now = ctx.now().nanos();
    let owner = owner(ctx, key);
    let net = ctx.beside();
    let machine = &net.dll().machine;
    if machine.dialing(owner) {
        return Ok(Step::Wait(Call::Dialing));
    }
    match machine.failure_by_now(owner, now) {
        Some(failure) => failed(ctx, told(failure)),
        None => succeeded(ctx, 0),
    }
}

/// 呼び出し `waiting` を一度試す。
pub(super) fn attempt(ctx: &mut Ctx<'_, '_, Ws2_32>, waiting: Waiting) -> Result<Step, End> {
    let Waiting { socket: _, key, call } = waiting;
    match call {
        Call::Connect { at, failure } => {
            if ctx.now().nanos() >= at {
                failed(ctx, told(failure))
            } else {
                Ok(Step::Wait(call))
            }
        }
        Call::Dialing => dialing(ctx, key),
        Call::Accept { name, length } => accepting(ctx, key, (name, length)),
        Call::Send { data, len } => sending(ctx, key, (data, len)),
        Call::Receive { data, filling, keep } => receiving(ctx, key, data, (filling, keep)),
        Call::ReceiveFrom { data, len, keep, name, name_length } => datagram::receiving(ctx, key, datagram::Attempt { data, len, keep, name: (name, name_length) }),
        Call::Select(selection) => selected::selecting(ctx, selection),
    }
}

/// `connect(ソケット, 番地, 長さ)`。
///
/// # 契約
/// - 拒む: AF_INET6 のソケットは `Unsupported`。最後のエラーを書けなければ End
/// - 後: UDP は相手を決めて 0 (断る宛先は `sake-net-core` の `winsock::datagram`) @test(sake::guests winudp::the_default_host_matches_windows)。TCP は待ち受けにつながれば 0 (待たないソケットは WSAEWOULDBLOCK)。いなければ約 2 秒後に WSAECONNREFUSED。127.0.0.0/8 の外は WSAENETUNREACH、多重の宛先と 255.255.255.255 は WSAEADDRNOTAVAIL @test(sake::guests winstream::the_default_host_matches_windows) @test(sake::guests winoutside::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — つないだ後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength)) -> Result<Reply, End>)]
fn connect(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, address, length): (SocketHandle, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "connect";
    let Opened { key, transport, family } = match opened(ctx, API, socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    if family == Family::Inet6 {
        return Err(unsupported(API, Ws2_32Case::UnmeasuredInet6Name));
    }
    let to = match destination(ctx, API, (address, length))? {
        Ok(to) => to,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    if transport == Transport::Datagram {
        let owner = owner(ctx, key);
        let answer = ctx.beside().dll_mut().machine.datagram_connect(owner, to);
        waits::changed(ctx)?;
        return answered(ctx, answer);
    }
    let nonblocking = nonblocking(ctx, key)?;
    let now = ctx.now().nanos();
    let owner = owner(ctx, key);
    match ctx.beside().dll_mut().machine.connect(owner, Dial { to, now }) {
        Err(denied) => ctx.fail(error_of(denied), SOCKET_ERROR),
        Ok(Connected::Joined) => {
            waits::changed(ctx)?;
            if nonblocking {
                return ctx.fail(WinError::WSA_WOULD_BLOCK, SOCKET_ERROR);
            }
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(0))
        }
        Ok(Connected::Dialing) => {
            waits::changed(ctx)?;
            if nonblocking {
                return ctx.fail(WinError::WSA_WOULD_BLOCK, SOCKET_ERROR);
            }
            waits::run(ctx, Waiting { socket: socket.0, key, call: Call::Dialing })
        }
        Ok(Connected::FailedAt { at, failure }) if nonblocking => {
            ctx.beside().dll_mut().machine.fail_later(owner, at, failure);
            ctx.fail(WinError::WSA_WOULD_BLOCK, SOCKET_ERROR)
        }
        Ok(Connected::FailedAt { at, failure }) => waits::run(ctx, Waiting { socket: socket.0, key, call: Call::Connect { at, failure } }),
    }
}

/// `accept(ソケット, 番地, 長さの入れ物)`。
///
/// # 契約
/// - 拒む: [`find`] の拒む番号、書けない引数、AF_INET6 のソケットは `Unsupported`。最後のエラーを書けなければ End
/// - 後: 列の初めの接続のソケットを返す。列が空なら待ち、待たないソケットは WSAEWOULDBLOCK。UDP は WSAEOPNOTSUPP、待ち受けていなければ WSAEINVAL @test(sake::guests winstream::the_default_host_matches_windows) @test(sake::guests winwait::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ソケットを作った後で番地か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, Va)) -> Result<Reply, End>)]
fn accept(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, name, length): (SocketHandle, Va, Va)) -> Result<Reply, End> {
    let key = match find(ctx, "accept", socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    waits::run(ctx, Waiting { socket: socket.0, key, call: Call::Accept { name, length } })
}

/// 受け付けを一度試す。
fn accepting(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, (name, length): (Va, Va)) -> Result<Step, End> {
    const API: &str = "accept";
    let (transport, family) = traits(ctx, key)?;
    let listener = owner(ctx, key);
    match ctx.beside().dll().machine.pending(listener, transport) {
        Err(denied) => return failed(ctx, error_of(denied)),
        Ok(false) if nonblocking(ctx, key)? => return failed(ctx, WinError::WSA_WOULD_BLOCK),
        Ok(false) => return Ok(Step::Wait(Call::Accept { name, length })),
        Ok(true) => {}
    }
    if family == Family::Inet6 {
        return Err(unsupported(API, Ws2_32Case::UnmeasuredInet6Name));
    }
    let named = name.get() != 0 && length.get() != 0;
    if named && too_short(ctx, API, length)? {
        return failed(ctx, WinError::WSA_FAULT);
    }
    let inherited = ctx.dll_mut().sockets.get_mut(key).map(|socket| (socket.kind, socket.nonblocking)).ok_or(state("確かめたソケットの覚えが無い"))?;
    let made = SocketKey(ctx.dll().sockets.serial().ok_or(unsupported(API, Ws2_32Case::SocketsExhausted))?);
    let handle: Handle = ctx.parts().1.handles.insert(Object::Socket(made)).ok_or(End::Limit(kome::Resource::Objects))?;
    ctx.dll_mut().sockets.add(made, handle, (inherited.0, family));
    ctx.dll_mut().sockets.get_mut(made).ok_or(state("作ったソケットの覚えが無い"))?.nonblocking = inherited.1;
    ctx.parts().1.deeds.mark(sake::win::companions::Deed::Socket);
    let owned = owner(ctx, made);
    let mut net = ctx.beside();
    let machine = &mut net.dll_mut().machine;
    let accepted = machine.accept(listener, transport).map_err(|_| state("受け付けを待つ接続が無い"))?;
    let remote = accepted.remote;
    machine.adopt(owned, accepted);
    if named {
        put_name(ctx, API, (name, length), remote)?;
    }
    waits::changed(ctx)?;
    succeeded(ctx, handle.0)
}

/// `send(ソケット, 内容, 長さ, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない旗、読めない内容、TCP の 16 MiB を超える長さは `Unsupported`。最後のエラーを書けなければ End
/// - 後: UDP は `connect` の相手へ一つの伝文を送る @test(sake::guests winudp::the_default_host_matches_windows)。TCP は NULL の内容か負の長さが WSAEFAULT で、相手の読み残しが 128 KiB より少なければ丸ごと送って長さを返し、他は待つ (待たないソケットは WSAEWOULDBLOCK) @test(sake::guests winstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送った後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn send(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, data, length, flags): (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End> {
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
pub(super) fn send_stream(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, key): (SocketHandle, SocketKey), sending: Sending) -> Result<Reply, End> {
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
fn sending(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, (data, len): (Va, u32)) -> Result<Step, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 内容を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn recv(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, data, length, flags): (SocketHandle, Va, DataLength, Flags)) -> Result<Reply, End> {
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
pub(super) fn receive_stream(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, key): (SocketHandle, SocketKey), receiving: Receiving) -> Result<Reply, End> {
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
fn receiving(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey, data: Va, (filling, keep): (Filling, bool)) -> Result<Step, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Number)) -> Result<Reply, End>)]
fn shutdown(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, how): (SocketHandle, Number)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, Va)) -> Result<Reply, End>)]
fn getpeername(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, name, length): (SocketHandle, Va, Va)) -> Result<Reply, End> {
    let key = match find(ctx, "getpeername", socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let owner = owner(ctx, key);
    let Some(remote) = ctx.beside().dll().machine.remote(owner) else { return ctx.fail(WinError::WSA_NOT_CONNECTED, SOCKET_ERROR) };
    write_name(ctx, "getpeername", (name, length), remote)
}
