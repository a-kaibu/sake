//! ソケットを作る・閉じる関数 (ws2_32 の `socket`・`closesocket`) と、開いているソケットの表。
//!
//! ソケットはハンドルの表の番号で、ws2_32 はその番号ごとの覚えを別に持つ。Windows 実機 (guest/sockopen.golden・
//! sockend.golden) で測った規則:
//! - どの関数も、WSAStartup の前と最後の WSACleanup の後は WSANOTINITIALISED (10093)、ソケットでない番号は WSAENOTSOCK (10038) で
//!   SOCKET_ERROR。成功は最後のエラーを 0 にする。
//! - closesocket は、覚えのある番号なら覚えを消してハンドルを閉じる。CloseHandle で先に閉じた番号も、覚えが残っているので一度だけ
//!   成功する。下位の 2 ビットを立てた番号は、覚えが無くてもハンドルがソケットなので閉じて成功し、元の番号の覚えは残る。
//! - 最後の WSACleanup は全ての覚えを消す。ハンドルは残り、CloseHandle で閉じられるが、もうソケットとしては使えない。

use std::collections::BTreeMap;

use crate::win::args::{AddressFamily, Protocol, SocketHandle, SocketKind};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ws2_32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::ws2_32::Ws2_32;

#[cfg(kani)]
mod proofs;
pub(super) mod options;

/// ソケットを作る・閉じる関数。
pub static APIS: [Api; 2] = [
    api!(Ws2_32, "socket", typed socket),
    api!(Ws2_32, "closesocket", typed closesocket),
];

/// INVALID_SOCKET と SOCKET_ERROR。
pub(super) const SOCKET_ERROR: u32 = u32::MAX;

/// ソケットの通し番号 (ハンドルの番号は使い回すので、別の番号で引く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SocketKey(u32);

/// ソケットの種類と、種類ごとの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// SOCK_STREAM (TCP)。
    Stream {
        /// TCP_NODELAY。
        nodelay: bool,
    },
    /// SOCK_DGRAM (UDP)。
    Datagram,
}

/// 一つのソケットの覚え。
#[derive(Clone, Copy, Debug)]
pub(super) struct Socket {
    /// 作ったときのハンドルの番号。
    handle: Handle,
    /// 種類。
    pub(super) kind: Kind,
    /// 待たない (FIONBIO)。
    pub(super) nonblocking: bool,
}

/// 開いているソケットの覚え。
#[derive(Debug, Default)]
pub(super) struct Sockets {
    entries: BTreeMap<SocketKey, Socket>,
    next: u32,
}

impl Sockets {
    /// ハンドルの番号 `handle` の覚えの通し番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: その番号で作って、まだ閉じていないソケット @test(sake::guests sockend::the_default_host_matches_windows)
    fn of(&self, handle: Handle) -> Option<SocketKey> {
        self.entries.iter().find(|(_, socket)| socket.handle == handle).map(|(key, _)| *key)
    }

    /// 全ての覚えを消す (最後の WSACleanup)。
    ///
    /// # 契約
    /// - 後: 覚えが無い @test(sake::guests sockend::the_default_host_matches_windows)
    /// - 変える: self.entries
    pub(super) fn forget(&mut self) {
        self.entries.clear();
    }
}

/// `socket` の引数を決めた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    /// 作るソケット。
    Make(Kind),
    /// このエラーで INVALID_SOCKET。
    Refuse(WinError),
    /// 測っていない組合せ。
    Unmeasured,
}

/// AF_INET。
const AF_INET: u32 = 2;
/// AF_INET6。
const AF_INET6: u32 = 23;
/// SOCK_STREAM。
const SOCK_STREAM: u32 = 1;
/// SOCK_DGRAM。
const SOCK_DGRAM: u32 = 2;
/// IPPROTO_TCP。
const IPPROTO_TCP: u32 = 6;
/// IPPROTO_UDP。
const IPPROTO_UDP: u32 = 17;

/// 家族 `family`・種類 `kind`・手順 `protocol` のソケット。
///
/// # 契約
/// - 後: AF_INET と AF_INET6 の、SOCK_STREAM と手順 0・TCP、SOCK_DGRAM と手順 0・UDP は作る。測った誤り (guest/sockopen.golden の bad.*・unspecified*) はそのエラー、他は測っていない @kani(ws2_socket_choices) @test(sake::guests sockopen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32, u32, u32) -> Choice)]
const fn choose(family: u32, kind: u32, protocol: u32) -> Choice {
    match family {
        AF_INET | AF_INET6 => {}
        0 if protocol == 0 && kind <= SOCK_STREAM => return Choice::Refuse(WinError::WSA_INVALID),
        77 if kind == SOCK_STREAM && protocol == 0 => return Choice::Refuse(WinError::WSA_FAMILY_NOT_SUPPORTED),
        _ => return Choice::Unmeasured,
    }
    match (kind, protocol) {
        (SOCK_STREAM, 0 | IPPROTO_TCP) => Choice::Make(Kind::Stream { nodelay: false }),
        (SOCK_DGRAM, 0 | IPPROTO_UDP) => Choice::Make(Kind::Datagram),
        (SOCK_STREAM, IPPROTO_UDP) => Choice::Refuse(WinError::WSA_PROTOCOL_NOT_SUPPORTED),
        (77, 0) => Choice::Refuse(WinError::WSA_KIND_NOT_SUPPORTED),
        _ => Choice::Unmeasured,
    }
}

/// `socket(家族, 種類, 手順)`。
///
/// # 契約
/// - 拒む: 測っていない組合せは `Unsupported`。ハンドルの表が一杯なら `End`。最後のエラーを書けなければ End
/// - 後: 始めていなければ WSANOTINITIALISED。[`choose`] のソケットのハンドルと最後のエラー 0、または INVALID_SOCKET とそのエラー @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ソケットを作った後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (AddressFamily, SocketKind, Protocol)) -> Result<Reply, End>)]
fn socket(ctx: &mut Ctx<'_, '_, Ws2_32>, (family, kind, protocol): (AddressFamily, SocketKind, Protocol)) -> Result<Reply, End> {
    const API: &str = "socket";
    if ctx.dll().started == 0 {
        return ctx.fail(WinError::WSA_NOT_INITIALISED, SOCKET_ERROR);
    }
    let kind = match choose(family.0, kind.0, protocol.0) {
        Choice::Make(kind) => kind,
        Choice::Refuse(error) => return ctx.fail(error, SOCKET_ERROR),
        Choice::Unmeasured => return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketArgs)),
    };
    let key = SocketKey(ctx.dll().sockets.next);
    let next = key.0.checked_add(1).ok_or(unsupported(API, Ws2_32Case::SocketsExhausted))?;
    let handle = ctx.parts().1.handles.insert(Object::Socket(key)).ok_or(End::Limit(kome::Resource::Objects))?;
    let sockets = &mut ctx.dll_mut().sockets;
    sockets.next = next;
    sockets.entries.insert(key, Socket { handle, kind, nonblocking: false });
    ctx.parts().1.deeds.mark(crate::win::companions::Deed::Socket);
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// `closesocket(ソケット)`。
///
/// # 契約
/// - 拒む: 閉じた後で別の物が同じ番号を使っているソケットは `Unsupported`。最後のエラーを書けなければ End
/// - 後: 始めていなければ WSANOTINITIALISED、ソケットでなければ WSAENOTSOCK で SOCKET_ERROR。他は覚えとハンドルを消して 0 と最後のエラー 0 (モジュールの説明の規則) @test(sake::guests sockend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle,)) -> Result<Reply, End>)]
fn closesocket(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket,): (SocketHandle,)) -> Result<Reply, End> {
    if ctx.dll().started == 0 {
        return ctx.fail(WinError::WSA_NOT_INITIALISED, SOCKET_ERROR);
    }
    let handle = Handle(socket.0);
    let object = ctx.core().handles.get(handle);
    match (ctx.dll().sockets.of(handle), object) {
        (Some(key), Some(Object::Socket(live))) if key == live => {
            ctx.parts().1.handles.remove(handle);
            ctx.dll_mut().sockets.entries.remove(&key);
        }
        (Some(key), None) => {
            ctx.dll_mut().sockets.entries.remove(&key);
        }
        (Some(_), Some(_)) => return Err(unsupported("closesocket", Ws2_32Case::SocketHandleClosed)),
        (None, Some(Object::Socket(live))) if ctx.dll().sockets.entries.contains_key(&live) => {
            ctx.parts().1.handles.remove(handle);
        }
        (None, _) => return ctx.fail(WinError::WSA_NOT_SOCKET, SOCKET_ERROR),
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// ソケットの関数 `api` の引数 `socket` のソケット。
///
/// # 契約
/// - 拒む: 閉じたハンドルの覚えの残る番号と、下位の 2 ビットを立てた番号は `Unsupported`
/// - 後: 開いているソケットの通し番号。始めていなければ WSANOTINITIALISED、ソケットでなければ WSAENOTSOCK @test(sake::guests sockend::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ソケットの番号はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&Ctx<Ws2_32>, &str, u32) -> Result<Result<SocketKey, WinError>, End>)]
pub(super) fn find(ctx: &Ctx<'_, '_, Ws2_32>, api: &'static str, socket: u32) -> Result<Result<SocketKey, WinError>, End> {
    if ctx.dll().started == 0 {
        return Ok(Err(WinError::WSA_NOT_INITIALISED));
    }
    let handle = Handle(socket);
    match (ctx.dll().sockets.of(handle), ctx.core().handles.get(handle)) {
        (Some(key), Some(Object::Socket(live))) if key == live => Ok(Ok(key)),
        (Some(_), _) => Err(unsupported(api, Ws2_32Case::SocketHandleClosed)),
        (None, Some(Object::Socket(live))) if ctx.dll().sockets.entries.contains_key(&live) => Err(unsupported(api, Ws2_32Case::SocketLowBits)),
        (None, _) => Ok(Err(WinError::WSA_NOT_SOCKET)),
    }
}
