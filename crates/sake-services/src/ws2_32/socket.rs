//! ソケットを作る・閉じる関数 (ws2_32 の `socket`・`closesocket`) と、開いているソケットの表。
//!
//! ソケットはハンドルの表の番号で、ws2_32 はその番号ごとの覚えを別に持つ。Windows 実機 (guest/sockopen.golden・
//! sockend.golden) で測った規則:
//! - どの関数も、WSAStartup の前と最後の WSACleanup の後は WSANOTINITIALISED (10093)、ソケットでない番号は WSAENOTSOCK (10038) で
//!   SOCKET_ERROR。成功は最後のエラーを 0 にする。
//! - 覚えの表と closesocket の規則は `sake-net-core` の `socket`。

use sake_net_core::socket::{Choice, Close, Family, Held, Lookup, Refusal, Sockets, choose};

use sake::win::args::{AddressFamily, Protocol, SocketHandle, SocketKind};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::ws2_32::cases::Ws2_32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, SocketKey};
use crate::ws2_32::Ws2_32;

pub(super) mod options;

/// ソケットを作る・閉じる関数。
pub static APIS: [Api; 2] = [
    api!(Ws2_32, "socket", socket),
    api!(Ws2_32, "closesocket", closesocket),
];

/// INVALID_SOCKET と SOCKET_ERROR。
pub(super) const SOCKET_ERROR: u32 = u32::MAX;

/// 開いているソケットの表。通し番号は [`SocketKey`]。
pub(super) type Table = Sockets<Handle, SocketKey>;

/// 拒む理由 `refusal` の Windows のエラー。
///
/// # 契約
/// - 後: 理由の名前の番号 @test(sake::guests sockopen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 全ての理由を扱う
pub(super) const fn error_of(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::Invalid => WinError::WSA_INVALID,
        Refusal::Fault => WinError::WSA_FAULT,
        Refusal::FamilyNotSupported => WinError::WSA_FAMILY_NOT_SUPPORTED,
        Refusal::ProtocolNotSupported => WinError::WSA_PROTOCOL_NOT_SUPPORTED,
        Refusal::KindNotSupported => WinError::WSA_KIND_NOT_SUPPORTED,
    }
}

/// ハンドルの表で番号 `handle` が指す物。
pub(super) fn held(ctx: &Ctx<'_, '_, Ws2_32>, handle: Handle) -> Held<SocketKey> {
    match ctx.core().handles.get(handle) {
        None => Held::Nothing,
        Some(Object::Socket(key)) => Held::Socket(key),
        Some(_) => Held::Other,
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
        Choice::Refuse(refusal) => return ctx.fail(error_of(refusal), SOCKET_ERROR),
        Choice::Unmeasured => return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketArgs)),
    };
    let key = SocketKey(ctx.dll().sockets.serial().ok_or(unsupported(API, Ws2_32Case::SocketsExhausted))?);
    let handle = ctx.parts().1.handles.insert(Object::Socket(key)).ok_or(End::Limit(kome::Resource::Objects))?;
    ctx.dll_mut().sockets.add(key, handle, (kind, Family::of(family.0)));
    ctx.parts().1.deeds.mark(sake::win::companions::Deed::Socket);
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
    let held = held(ctx, handle);
    match ctx.dll_mut().sockets.close(handle, held) {
        Close::Closed { remove_handle: true } => {
            ctx.parts().1.handles.remove(handle);
        }
        Close::Closed { remove_handle: false } => {}
        Close::Reused => return Err(unsupported("closesocket", Ws2_32Case::SocketHandleClosed)),
        Close::NotSocket => return ctx.fail(WinError::WSA_NOT_SOCKET, SOCKET_ERROR),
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
pub(super) fn find(ctx: &Ctx<'_, '_, Ws2_32>, api: &'static str, socket: u32) -> Result<Result<SocketKey, WinError>, End> {
    if ctx.dll().started == 0 {
        return Ok(Err(WinError::WSA_NOT_INITIALISED));
    }
    let handle = Handle(socket);
    match ctx.dll().sockets.lookup(handle, held(ctx, handle)) {
        Lookup::Open(key) => Ok(Ok(key)),
        Lookup::Closed(_) | Lookup::Reused => Err(unsupported(api, Ws2_32Case::SocketHandleClosed)),
        Lookup::Alias => Err(unsupported(api, Ws2_32Case::SocketLowBits)),
        Lookup::Unknown => Ok(Err(WinError::WSA_NOT_SOCKET)),
    }
}
