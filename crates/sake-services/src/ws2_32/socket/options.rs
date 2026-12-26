//! ソケットの設定と名前 (ws2_32 の `setsockopt`・`getsockopt`・`ioctlsocket`・`getsockname`・`getpeername`)。
//!
//! 値の形と長さの規則は `sake-net-core` の `socket` (Windows 実機の guest/sockopen.golden・sockend.golden で測った)。名前の付いて
//! いないソケットの getsockname は WSAEINVAL、繋がっていないソケットの getpeername は WSAENOTCONN。

use sake::win::ctx::Capacity;
use sake::win::args::{IoctlCode, SockOptLevel, SockOptName, SocketHandle};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::ws2_32::cases::Ws2_32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, SocketKey};
use sake::win::state;
use sake_net_core::socket::{Got, Kind, Socket, SocketOption, got, option_of};
use crate::ws2_32::Ws2_32;

use super::{SOCKET_ERROR, error_of, find};

/// 設定と名前の関数。
pub static APIS: [Api; 5] = [
    api!(Ws2_32, "getpeername", getpeername),
    api!(Ws2_32, "getsockname", getsockname),
    api!(Ws2_32, "getsockopt", getsockopt),
    api!(Ws2_32, "ioctlsocket", ioctlsocket),
    api!(Ws2_32, "setsockopt", setsockopt),
];

/// FIONBIO。
const FIONBIO: u32 = 0x8004_667E;

/// 通し番号 `key` のソケットの覚え。
fn entry<'c>(ctx: &'c mut Ctx<'_, '_, Ws2_32>, key: SocketKey) -> Result<&'c mut Socket<Handle>, End> {
    ctx.dll_mut().sockets.get_mut(key).ok_or(state("確かめたソケットの覚えが無い"))
}

/// 成功の返事: 最後のエラーを 0 にして 0 を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ End
/// - 後: 最後のエラーが 0 で、返す値も 0 @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn done(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// `getsockopt(ソケット, 段, 番号, 入れ物, 長さの入れ物)`。
///
/// # 契約
/// - 拒む: 測っていない設定、読めないか書けない引数、負の長さは `Unsupported`。最後のエラーを書けなければ End
/// - 後: [`find`] のエラーなら SOCKET_ERROR。[`got`] の値と長さを書いて 0、またはそのエラーで SOCKET_ERROR @test(sake::guests sockopen::the_default_host_matches_windows) @test(sake::guests sockend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書いた後で長さか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, SockOptLevel, SockOptName, Va, Va)) -> Result<Reply, End>)]
fn getsockopt(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, level, name, value, length): (SocketHandle, SockOptLevel, SockOptName, Va, Va)) -> Result<Reply, End> {
    const API: &str = "getsockopt";
    let key = match find(ctx, API, socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let option = option_of(level.0, name.0).ok_or(unsupported(API, Ws2_32Case::UnmeasuredSocketOption))?;
    let kind = entry(ctx, key)?.kind;
    let process = ctx.core().process;
    let room = abi::read_value::<u32>(process, ctx.env(), length).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    if room > i32::MAX.unsigned_abs() {
        return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketOption));
    }
    let bytes = match got(kind, option, room) {
        Got::Byte(byte) => vec![byte],
        Got::Word(word) => word.to_le_bytes().to_vec(),
        Got::Refused(refusal, told) => {
            if let Some(told) = told {
                abi::write_u32(process, ctx.env(), length, told).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
            }
            return ctx.fail(error_of(refusal), SOCKET_ERROR);
        }
    };
    let told = u32::try_from(bytes.len()).map_err(|_| state("設定の値の長さ"))?;
    abi::write_bytes(process, ctx.env(), value, &bytes).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    abi::write_u32(process, ctx.env(), length, told).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    done(ctx)
}

/// `setsockopt(ソケット, 段, 番号, 値, 長さ)`。
///
/// # 契約
/// - 拒む: TCP_NODELAY でない設定、読めない値、負の長さは `Unsupported`。最後のエラーを書けなければ End
/// - 後: [`find`] のエラーなら SOCKET_ERROR。UDP のソケットは WSAEINVAL、NULL の値か長さ 0 は WSAEFAULT で SOCKET_ERROR。他は値の初めのバイトが 0 でなければ TCP_NODELAY を立て、0 なら下ろして 0 @test(sake::guests sockopen::the_default_host_matches_windows) @test(sake::guests sockend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 設定を変えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, SockOptLevel, SockOptName, Va, Capacity)) -> Result<Reply, End>)]
fn setsockopt(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, level, name, value, length): (SocketHandle, SockOptLevel, SockOptName, Va, Capacity)) -> Result<Reply, End> {
    const API: &str = "setsockopt";
    let key = match find(ctx, API, socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    match option_of(level.0, name.0) {
        Some(SocketOption::NoDelay) if length.0 <= i32::MAX.unsigned_abs() => {}
        Some(_) | None => return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketOption)),
    }
    if entry(ctx, key)?.kind == Kind::Datagram {
        return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR);
    }
    if value.get() == 0 || length.0 == 0 {
        return ctx.fail(WinError::WSA_FAULT, SOCKET_ERROR);
    }
    let [first] = abi::read_value::<[u8; 1]>(ctx.core().process, ctx.env(), value).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    entry(ctx, key)?.kind = Kind::Stream { nodelay: first != 0 };
    done(ctx)
}

/// `ioctlsocket(ソケット, 命令, 引数)`。
///
/// # 契約
/// - 拒む: FIONBIO でない命令と読めない引数は `Unsupported`。最後のエラーを書けなければ End
/// - 後: [`find`] のエラーなら SOCKET_ERROR。他は引数が 0 でなければ待たないソケット、0 なら待つソケットにして 0 @test(sake::guests sockopen::the_default_host_matches_windows) @test(sake::guests sockend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 設定を変えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, IoctlCode, Va)) -> Result<Reply, End>)]
fn ioctlsocket(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, command, argument): (SocketHandle, IoctlCode, Va)) -> Result<Reply, End> {
    const API: &str = "ioctlsocket";
    let key = match find(ctx, API, socket.0)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    if command.0 != FIONBIO {
        return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketCommand));
    }
    let on = abi::read_value::<u32>(ctx.core().process, ctx.env(), argument).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    entry(ctx, key)?.nonblocking = on != 0;
    done(ctx)
}

/// `getsockname(ソケット, アドレス, 長さ)`。
///
/// # 契約
/// - 拒む: [`find`] の拒む番号は `Unsupported`。最後のエラーを書けなければ End
/// - 後: [`find`] のエラー、または WSAEINVAL (sake にソケットへ名前を付ける関数は無いので、どのソケットも名前が無い) で SOCKET_ERROR。何も書かない @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, Va)) -> Result<Reply, End>)]
fn getsockname(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, _, _): (SocketHandle, Va, Va)) -> Result<Reply, End> {
    let error = match find(ctx, "getsockname", socket.0)? {
        Ok(_) => WinError::WSA_INVALID,
        Err(error) => error,
    };
    ctx.fail(error, SOCKET_ERROR)
}

/// `getpeername(ソケット, アドレス, 長さ)`。
///
/// # 契約
/// - 拒む: [`find`] の拒む番号は `Unsupported`。最後のエラーを書けなければ End
/// - 後: [`find`] のエラー、または WSAENOTCONN (sake にソケットを繋ぐ関数は無い) で SOCKET_ERROR。何も書かない @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (SocketHandle, Va, Va)) -> Result<Reply, End>)]
fn getpeername(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, _, _): (SocketHandle, Va, Va)) -> Result<Reply, End> {
    let error = match find(ctx, "getpeername", socket.0)? {
        Ok(_) => WinError::WSA_NOT_CONNECTED,
        Err(error) => error,
    };
    ctx.fail(error, SOCKET_ERROR)
}
