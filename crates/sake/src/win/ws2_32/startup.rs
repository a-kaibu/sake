//! Windows ソケットの始まりと終わり (ws2_32 の `WSAStartup`・`WSACleanup`・`WSAGetLastError`)。
//!
//! 全て Windows 実機 (guest/wsastart.golden) で測った:
//! - WSAStartup は WSADATA に、使う版・最高の版 2.2・説明 "WinSock 2.0"・状態 "Running"・ソケットの最大数と UDP の最大の
//!   大きさ (1.1 だけ 0x7FFF と 0xFFBB、他は 0) を書く。使う版は頼んだ版 (2.2 より上なら 2.2)。主の版 0 は
//!   WSAVERNOTSUPPORTED (10092) を返すが、WSADATA は 2.2 として書き、始めた数に入れない。
//! - 始めた数が 0 のときに成功した WSAStartup は最後のエラーを 0 にし (全て返した後も。guest/sockend.golden の open.restart)、他と失敗は変えない。
//! - WSACleanup は始めた数があれば一つ減らして 0 と最後のエラー 0、無ければ SOCKET_ERROR (-1) と WSANOTINITIALISED (10093)。
//! - WSAGetLastError は最後のエラー (GetLastError と同じ値)。

#[cfg(kani)]
mod proofs;

use crate::win::args::{WsaVersion};
use crate::win::cases::Ws2_32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::ws2_32::Ws2_32;

/// 始まりと終わりの関数。
pub static APIS: [Api; 3] = [
    api!(Ws2_32, "WSAStartup", typed wsa_startup),
    api!(Ws2_32, "WSACleanup", typed wsa_cleanup),
    api!(Ws2_32, "WSAGetLastError", typed wsa_get_last_error),
];

/// WSAVERNOTSUPPORTED。
const WSAVERNOTSUPPORTED: u32 = 10092;
/// SOCKET_ERROR。
const SOCKET_ERROR: u32 = 0xFFFF_FFFF;
/// 最高の版 (2.2)。
const HIGHEST: u16 = 0x0202;
/// WSADATA の説明の文 (szDescription、4 バイト目から)。
const DESCRIPTION: &[u8] = b"WinSock 2.0\0";
/// WSADATA の状態の文 (szSystemStatus、261 バイト目から)。
const STATUS: &[u8] = b"Running\0";
/// WSADATA の szSystemStatus の位置。
const STATUS_AT: u32 = 4 + 257;
/// WSADATA の iMaxSockets の位置 (iMaxUdpDg が続く)。
const LIMITS_AT: u32 = STATUS_AT + 129;

/// 頼んだ版に WSAStartup が書く WSADATA の欄と答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Negotiated {
    /// 使う版 (wVersion)。
    pub version: u16,
    /// ソケットの最大数 (iMaxSockets)。
    pub max_sockets: u16,
    /// UDP の最大の大きさ (iMaxUdpDg)。
    pub max_udp: u16,
    /// 扱える版か (偽なら WSAVERNOTSUPPORTED を返し、始めた数に入れない)。
    pub supported: bool,
}

/// 頼んだ版 `requested` (下位のバイトが主の版、上位が副の版) の WSADATA の欄と答え。
///
/// # 契約
/// - 拒む: Windows で測った 0.0・1.1・2.0・2.2・3.3 の他は `None`
/// - 後: 0.0 は扱えず 2.2 として書く。1.1 は 1.1 とソケットの最大数 0x7FFF・UDP の 0xFFBB。2.0・2.2 は頼んだ版、3.3 は 2.2 で、最大数は 0 (guest/wsastart.golden の start.*) @test(sake::guests wsastart::the_default_host_matches_windows) @kani(ws2_startup_versions)
///
/// 篩型で絞らない: 版はどの値でも (表と比べるだけ)
#[flux_rs::spec(fn(u16) -> Option<Negotiated>)]
pub const fn negotiate(requested: u16) -> Option<Negotiated> {
    match requested {
        0x0000 => Some(Negotiated { version: HIGHEST, max_sockets: 0, max_udp: 0, supported: false }),
        0x0101 => Some(Negotiated { version: 0x0101, max_sockets: 0x7FFF, max_udp: 0xFFBB, supported: true }),
        0x0002 | 0x0202 => Some(Negotiated { version: requested, max_sockets: 0, max_udp: 0, supported: true }),
        0x0303 => Some(Negotiated { version: HIGHEST, max_sockets: 0, max_udp: 0, supported: true }),
        _ => None,
    }
}

/// `WSAStartup(版, WSADATA)`。
///
/// # 契約
/// - 拒む: [`negotiate`] の拒む版、NULL の WSADATA、全て WSACleanup した後の WSAStartup (Windows で測っていない)、書けない WSADATA なら `End`
/// - 後: WSADATA に [`negotiate`] の版・最高の版 2.2・説明・状態・最大数を書く (lpVendorInfo と文字列の後ろは書かない)。扱える版は始めた数を一つ足して 0 を返し、プロセスで最初の成功なら最後のエラーを 0 にする。扱えない版は WSAVERNOTSUPPORTED を返して最後のエラーを変えない @test(sake::guests wsastart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WSADATA を書く途中で止まる (始めた数は書いた後で足す)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (WsaVersion, Va)) -> Result<Reply, End>)]
fn wsa_startup(ctx: &mut Ctx<'_, '_, Ws2_32>, (requested, data): (WsaVersion, Va)) -> Result<Reply, End> {
    const API: &str = "WSAStartup";
    let [low, high, ..] = requested.0.to_le_bytes();
    let Some(negotiated) = negotiate(u16::from_le_bytes([low, high])) else { return Err(unsupported(API, Ws2_32Case::UnmeasuredWinsockVersion)) };
    if data.get() == 0 {
        return Err(unsupported(API, Ws2_32Case::NullWsaData));
    }
    let [v0, v1] = negotiated.version.to_le_bytes();
    let [h0, h1] = HIGHEST.to_le_bytes();
    let mut head = vec![v0, v1, h0, h1];
    head.extend_from_slice(DESCRIPTION);
    let [s0, s1] = negotiated.max_sockets.to_le_bytes();
    let [u0, u1] = negotiated.max_udp.to_le_bytes();
    let base = data;
    let process = ctx.core().process;
    for (at, bytes) in [(0, head), (STATUS_AT, STATUS.to_vec()), (LIMITS_AT, vec![s0, s1, u0, u1])] {
        abi::write_bytes(process, ctx.env(), base.wrapping_add(at), &bytes).or_unsupported(API, Ws2_32Case::UnwritableWsaData)?;
    }
    if !negotiated.supported {
        return Ok(Reply::Return(WSAVERNOTSUPPORTED));
    }
    let first = ctx.dll().started == 0;
    let state = ctx.dll_mut();
    state.started = state.started.saturating_add(1);
    if first {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(0))
}

/// `WSACleanup()`。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: 始めた数があれば一つ減らして 0 と最後のエラー 0。最後の一つなら全てのソケットの覚えを消す (guest/sockend.golden の open.*)。無ければ SOCKET_ERROR と WSANOTINITIALISED (guest/wsastart.golden の cleanup.*) @test(sake::guests wsastart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, ()) -> Result<Reply, End>)]
fn wsa_cleanup(ctx: &mut Ctx<'_, '_, Ws2_32>, (): ()) -> Result<Reply, End> {
    let Some(left) = ctx.dll().started.checked_sub(1) else { return ctx.fail(WinError::WSA_NOT_INITIALISED, SOCKET_ERROR) };
    ctx.dll_mut().started = left;
    if left == 0 {
        ctx.dll_mut().sockets.forget();
    }
    ctx.fail(WinError::SUCCESS, 0)
}

/// `WSAGetLastError()`。
///
/// # 契約
/// - 拒む: スレッド環境を読めなければ `End`
/// - 後: 呼び出したスレッドの最後のエラー (guest/wsastart.golden の wsa=) @test(sake::guests wsastart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むだけで何も変えない
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, ()) -> Result<Reply, End>)]
fn wsa_get_last_error(ctx: &mut Ctx<'_, '_, Ws2_32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(super::needs::last_error(ctx)?))
}
