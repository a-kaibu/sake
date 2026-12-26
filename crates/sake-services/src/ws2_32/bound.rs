//! ソケットの番地と待ち受け (ws2_32 の `bind`・`listen`・`getsockname`)。
//!
//! 誰が番地と port を持つかの規則は `sake-net-core` の `winsock` で、ここはゲストの引数を読み、答えを書き戻す。
//! Windows 実機 (guest/winbind.golden) で測った断り方の順は、ソケットでない番号、短いか NULL の番地 (WSAEFAULT)、番地を
//! 持っている (WSAEINVAL)、家族の違い (WSAEAFNOSUPPORT)、番地と port。

use kome::ProcessId;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{SocketHandle, DataLength, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::SocketKey;
use sake::win::state;
use sake_net_core::inet::{Endpoint, Transport};
use sake_net_core::socket::{Family, Kind};
use sake_net_core::winsock::{Denied, NAME, read, written};

use crate::ws2_32::Ws2_32;
use crate::ws2_32::cases::Ws2_32Case;
use crate::ws2_32::socket::{SOCKET_ERROR, find};

/// 番地と待ち受けの関数。
pub static APIS: [Api; 3] = [
    api!(Ws2_32, "bind", bind),
    api!(Ws2_32, "getsockname", getsockname),
    api!(Ws2_32, "listen", listen),
];

/// AF_INET。
pub(super) const AF_INET: u16 = 2;
/// sockaddr_in6 の大きさ。
const NAME6: i32 = 28;

/// 拒む理由 `denied` の Windows のエラー。
pub(super) const fn error_of(denied: Denied) -> WinError {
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

/// ソケット `key` の種類と家族。
pub(super) fn traits(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey) -> Result<(Transport, Family), End> {
    let socket = ctx.dll_mut().sockets.get_mut(key).ok_or(state("確かめたソケットの覚えが無い"))?;
    let transport = match socket.kind {
        Kind::Stream { .. } => Transport::Stream,
        Kind::Datagram => Transport::Datagram,
    };
    Ok((transport, socket.family))
}

/// `address` の sockaddr_in の家族と、番地と port。
pub(super) fn read_name(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, address: Va) -> Result<(u16, Endpoint), End> {
    let mut name = [0u8; NAME];
    let process = ctx.core().process;
    abi::read_into(process, ctx.env(), address, &mut name).or_unsupported(api, Ws2_32Case::SocketBadPointer)?;
    Ok(read(name))
}

/// AF_INET の宛先 `(address, length)`。NULL か 16 に足りなければ WSAEFAULT、家族が違えば WSAEAFNOSUPPORT。
pub(super) fn destination(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, (address, length): (Va, DataLength)) -> Result<Result<Endpoint, WinError>, End> {
    if address.get() == 0 || length.0.cast_signed() < 16 {
        return Ok(Err(WinError::WSA_FAULT));
    }
    let (named, to) = read_name(ctx, api, address)?;
    Ok(if named == AF_INET { Ok(to) } else { Err(WinError::WSA_FAMILY_NOT_SUPPORTED) })
}

/// 開いているソケットの通し番号と、種類と家族。
pub(super) struct Opened {
    /// 通し番号。
    pub(super) key: SocketKey,
    /// TCP か UDP か。
    pub(super) transport: Transport,
    /// 番地の家族。
    pub(super) family: Family,
}

/// ソケットの関数 `api` の引数 `socket` のソケット。断るエラーは [`find`] のもの。
pub(super) fn opened(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, socket: SocketHandle) -> Result<Result<Opened, WinError>, End> {
    let key = match find(ctx, api, socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(Err(error)),
    };
    let (transport, family) = traits(ctx, key)?;
    Ok(Ok(Opened { key, transport, family }))
}

/// 呼び出したプロセスのソケット `key` の、通信の表での名前。
pub(super) const fn owner(ctx: &Ctx<'_, '_, Ws2_32>, key: SocketKey) -> (ProcessId, SocketKey) {
    (ctx.core().process, key)
}

/// 表の答え `answer` の返事。
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Ws2_32>, answer: Result<(), Denied>) -> Result<Reply, End> {
    match answer {
        Ok(()) => {
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(0))
        }
        Err(denied) => ctx.fail(error_of(denied), SOCKET_ERROR),
    }
}

/// `bind(ソケット, 番地, 長さ)`。
///
/// # 契約
/// - 拒む: 読めない番地と、AF_INET6 のソケットの AF_INET6 の番地は `Unsupported`。最後のエラーを書けなければ End
/// - 後: モジュールの説明の順で断るか、番地と port を持たせて 0 @test(sake::guests winbind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を持たせた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, DataLength)) -> Result<Reply, End>)]
fn bind(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, address, length): (SocketHandle, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "bind";
    let Opened { key, transport, family } = match opened(ctx, API, socket)? {
        Ok(opened) => opened,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let needed = match family {
        Family::Inet => 16,
        Family::Inet6 => NAME6,
    };
    if address.get() == 0 || length.0.cast_signed() < needed {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    let (named, wanted) = read_name(ctx, API, address)?;
    let owner = owner(ctx, key);
    if ctx.beside().dll().machine.name(owner).is_some() {
        return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR);
    }
    match family {
        Family::Inet if named == AF_INET => {}
        Family::Inet6 if named != AF_INET => return Err(unsupported(API, Ws2_32Case::UnmeasuredInet6Name)),
        Family::Inet | Family::Inet6 => return ctx.fail(WinError::WSA_FAMILY_NOT_SUPPORTED, SOCKET_ERROR),
    }
    let answer = ctx.beside().dll_mut().machine.bind(owner, transport, wanted);
    answered(ctx, answer)
}

/// `listen(ソケット, 待たせる数)`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ End
/// - 後: 番地を持つ TCP のソケットは待ち受けて 0。UDP は WSAEOPNOTSUPP、番地が無ければ WSAEINVAL @test(sake::guests winbind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ち受けた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Number)) -> Result<Reply, End>)]
fn listen(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, backlog): (SocketHandle, Number)) -> Result<Reply, End> {
    let key = match find(ctx, "listen", socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let (transport, _) = traits(ctx, key)?;
    let owner = owner(ctx, key);
    let answer = ctx.beside().dll_mut().machine.listen(owner, transport, backlog.0.cast_signed());
    answered(ctx, answer)
}

/// `getsockname(ソケット, 番地, 長さの入れ物)`。
///
/// # 契約
/// - 拒む: 読めないか書けない引数は `Unsupported`。最後のエラーを書けなければ End
/// - 後: 番地が無ければ WSAEINVAL、NULL の番地か長さと 16 に足りない長さは WSAEFAULT で何も書かない。他は sockaddr_in と長さ 16 を書いて 0 @test(sake::guests winbind::the_default_host_matches_windows) @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で長さか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, Va)) -> Result<Reply, End>)]
fn getsockname(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, out, length): (SocketHandle, Va, Va)) -> Result<Reply, End> {
    const API: &str = "getsockname";
    let key = match find(ctx, API, socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let owner = owner(ctx, key);
    let Some(name) = ctx.beside().dll().machine.name(owner) else { return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR) };
    write_name(ctx, API, (out, length), name)
}

/// 番地と長さの入れ物 `(out, length)` へ `name` を書いて 0。NULL か 16 に足りない長さは WSAEFAULT で何も書かない。
pub(super) fn write_name(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, (out, length): (Va, Va), name: Endpoint) -> Result<Reply, End> {
    if out.get() == 0 || length.get() == 0 {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    if too_short(ctx, api, length)? {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    put_name(ctx, api, (out, length), name)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// 長さの入れ物 `length` の値が sockaddr_in の 16 に足りないか。
pub(super) fn too_short(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, length: Va) -> Result<bool, End> {
    let process = ctx.core().process;
    let room = abi::read_value::<u32>(process, ctx.env(), length).or_unsupported(api, Ws2_32Case::SocketBadPointer)?;
    Ok(room.cast_signed() < 16)
}

/// `out` へ sockaddr_in の `name` を、`length` へ 16 を書く。
pub(super) fn put_name(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, (out, length): (Va, Va), name: Endpoint) -> Result<(), End> {
    let process = ctx.core().process;
    abi::write_bytes(process, ctx.env(), out, &written(name)).or_unsupported(api, Ws2_32Case::SocketBadPointer)?;
    abi::write_bytes(process, ctx.env(), length, &16u32.to_le_bytes()).or_unsupported(api, Ws2_32Case::SocketBadPointer)?;
    Ok(())
}
