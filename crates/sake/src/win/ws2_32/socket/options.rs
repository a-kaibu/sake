//! ソケットの設定と名前と、バイトの並びと最後のエラー (ws2_32 の `setsockopt`・`getsockopt`・`ioctlsocket`・`getsockname`・
//! `getpeername`・`htons`・`ntohs`・`WSASetLastError`)。
//!
//! Windows 実機 (guest/sockopen.golden・sockend.golden) で測った規則:
//! - TCP_NODELAY は一バイトの値で、読むと 1 バイトだけを書いて長さを 1 にする。入れるときは初めのバイトだけを見る。UDP のソケットは
//!   WSAEINVAL で、読むなら長さを 0 にする。長さ 0 と NULL の値は WSAEFAULT。
//! - SO_TYPE と SO_ERROR は 4 バイトの値で、足りない長さは WSAEFAULT で変えず、長すぎる長さは 4 にする。
//! - 名前の付いていないソケットの getsockname は WSAEINVAL、繋がっていないソケットの getpeername は WSAENOTCONN。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ws2_32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;
use crate::win::ws2_32::Ws2_32;

use super::{Kind, SOCKET_ERROR, Socket, SocketKey, find};

#[cfg(kani)]
mod proofs;

/// 設定と名前の関数。
pub static APIS: [Api; 8] = [
    api!(Ws2_32, "WSASetLastError", wsa_set_last_error),
    api!(Ws2_32, "getpeername", getpeername),
    api!(Ws2_32, "getsockname", getsockname),
    api!(Ws2_32, "getsockopt", getsockopt),
    api!(Ws2_32, "htons", swap_short),
    api!(Ws2_32, "ioctlsocket", ioctlsocket),
    api!(Ws2_32, "ntohs", swap_short),
    api!(Ws2_32, "setsockopt", setsockopt),
];

/// SOL_SOCKET。
const SOL_SOCKET: u32 = 0xFFFF;
/// SO_ERROR。
const SO_ERROR: u32 = 0x1007;
/// SO_TYPE。
const SO_TYPE: u32 = 0x1008;
/// IPPROTO_TCP の設定の段。
const LEVEL_TCP: u32 = 6;
/// TCP_NODELAY。
const TCP_NODELAY: u32 = 1;
/// FIONBIO。
const FIONBIO: u32 = 0x8004_667E;

/// 扱う設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SocketOption {
    /// TCP_NODELAY。
    NoDelay,
    /// SO_TYPE。
    Type,
    /// SO_ERROR。
    Error,
}

/// 段 `level` の番号 `name` の設定。
///
/// # 契約
/// - 拒む: 測っていない設定は `None`
/// - 後: 段と番号の組の設定 @kani(ws2_option_answers)
///
/// 篩型で絞らない: 段と番号はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32, u32) -> Option<SocketOption>)]
const fn option_of(level: u32, name: u32) -> Option<SocketOption> {
    match (level, name) {
        (LEVEL_TCP, TCP_NODELAY) => Some(SocketOption::NoDelay),
        (SOL_SOCKET, SO_TYPE) => Some(SocketOption::Type),
        (SOL_SOCKET, SO_ERROR) => Some(SocketOption::Error),
        _ => None,
    }
}

/// 設定を読む答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Got {
    /// 1 バイトの値。
    Byte(u8),
    /// 4 バイトの値。
    Word(u32),
    /// エラーと、書き直す長さ (`None` なら長さは変えない)。
    Refused(WinError, Option<u32>),
}

/// 種類 `kind` のソケットの設定 `option` を、長さ `length` の入れ物へ読む答え。
///
/// # 契約
/// - 後: モジュールの説明の規則。SO_ERROR は、sake のソケットに遅れて届く失敗が無いので 0 @kani(ws2_option_answers) @test(sake::guests sockopen::the_default_host_matches_windows) @test(sake::guests sockend::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(Kind, SocketOption, u32) -> Got)]
const fn got(kind: Kind, option: SocketOption, length: u32) -> Got {
    match (option, kind) {
        (SocketOption::NoDelay, Kind::Datagram) => Got::Refused(WinError::WSA_INVALID, Some(0)),
        (SocketOption::NoDelay, Kind::Stream { .. }) if length == 0 => Got::Refused(WinError::WSA_FAULT, None),
        (SocketOption::NoDelay, Kind::Stream { nodelay }) => Got::Byte(if nodelay { 1 } else { 0 }),
        (SocketOption::Type | SocketOption::Error, _) if length < 4 => Got::Refused(WinError::WSA_FAULT, None),
        (SocketOption::Type, Kind::Stream { .. }) => Got::Word(super::SOCK_STREAM),
        (SocketOption::Type, Kind::Datagram) => Got::Word(super::SOCK_DGRAM),
        (SocketOption::Error, _) => Got::Word(0),
    }
}

/// 通し番号 `key` のソケットの覚え。
///
/// # 契約
/// - 拒む: 無ければ `state` の失敗 ([`find`] が確かめてある)
/// - 後: その覚え
/// - 変える: ctx
/// - 失敗: 何も変えない
fn entry<'c>(ctx: &'c mut Ctx<'_, '_, Ws2_32>, key: SocketKey) -> Result<&'c mut Socket, End> {
    ctx.dll_mut().sockets.entries.get_mut(&key).ok_or(state("確かめたソケットの覚えが無い"))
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
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32, u32, u32, Va, Va)) -> Result<Reply, End>)]
fn getsockopt(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, level, name, value, length): (u32, u32, u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "getsockopt";
    let key = match find(ctx, API, socket)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    let option = option_of(level, name).ok_or(unsupported(API, Ws2_32Case::UnmeasuredSocketOption))?;
    let kind = entry(ctx, key)?.kind;
    let process = ctx.core().process;
    let room = abi::read_value::<u32>(process, ctx.env(), length).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
    if room > i32::MAX.unsigned_abs() {
        return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketOption));
    }
    let bytes = match got(kind, option, room) {
        Got::Byte(byte) => vec![byte],
        Got::Word(word) => word.to_le_bytes().to_vec(),
        Got::Refused(error, told) => {
            if let Some(told) = told {
                abi::write_u32(process, ctx.env(), length, told).or_unsupported(API, Ws2_32Case::SocketBadPointer)?;
            }
            return ctx.fail(error, SOCKET_ERROR);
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
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32, u32, u32, Va, u32)) -> Result<Reply, End>)]
fn setsockopt(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, level, name, value, length): (u32, u32, u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "setsockopt";
    let key = match find(ctx, API, socket)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    match option_of(level, name) {
        Some(SocketOption::NoDelay) if length <= i32::MAX.unsigned_abs() => {}
        Some(_) | None => return Err(unsupported(API, Ws2_32Case::UnmeasuredSocketOption)),
    }
    if entry(ctx, key)?.kind == Kind::Datagram {
        return ctx.fail(WinError::WSA_INVALID, SOCKET_ERROR);
    }
    if value.get() == 0 || length == 0 {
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
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32, u32, Va)) -> Result<Reply, End>)]
fn ioctlsocket(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, command, argument): (u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "ioctlsocket";
    let key = match find(ctx, API, socket)? {
        Ok(key) => key,
        Err(error) => return ctx.fail(error, SOCKET_ERROR),
    };
    if command != FIONBIO {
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
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32, Va, Va)) -> Result<Reply, End>)]
fn getsockname(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, _, _): (u32, Va, Va)) -> Result<Reply, End> {
    let error = find(ctx, "getsockname", socket)?.err().unwrap_or(WinError::WSA_INVALID);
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
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32, Va, Va)) -> Result<Reply, End>)]
fn getpeername(ctx: &mut Ctx<'_, '_, Ws2_32>, (socket, _, _): (u32, Va, Va)) -> Result<Reply, End> {
    let error = find(ctx, "getpeername", socket)?.err().unwrap_or(WinError::WSA_NOT_CONNECTED);
    ctx.fail(error, SOCKET_ERROR)
}

/// `htons(値)` と `ntohs(値)`。
///
/// # 契約
/// - 後: 下位の 16 ビットの二つのバイトを入れ替えた値。最後のエラーは変えない @kani(ws2_option_answers) @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 拒む: なし
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの値はどの値でも (入れ替えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32,)) -> Result<Reply, End>)]
const fn swap_short(_: &mut Ctx<'_, '_, Ws2_32>, (value,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(swapped(value)))
}

/// 下位の 16 ビットの二つのバイトを入れ替えた値。
///
/// # 契約
/// - 後: 上位の 16 ビットは 0 @kani(ws2_option_answers)
///
/// 篩型で絞らない: 値はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> u32)]
const fn swapped(value: u32) -> u32 {
    let [low, high, _, _] = value.to_le_bytes();
    u32::from_le_bytes([high, low, 0, 0])
}

/// `WSASetLastError(値)`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ End
/// - 後: GetLastError と WSAGetLastError が `error` を返す @test(sake::guests sockopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (u32,)) -> Result<Reply, End>)]
fn wsa_set_last_error(ctx: &mut Ctx<'_, '_, Ws2_32>, (error,): (u32,)) -> Result<Reply, End> {
    ctx.fail(WinError::of_guest(error), 0)
}
