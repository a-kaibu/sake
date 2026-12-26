//! バイト順と IPv4 の住所の文字列 (ws2_32 の `htonl`・`htons`・`ntohl`・`ntohs`・`inet_addr`・`inet_ntoa`) と `WSASetLastError`。
//!
//! 全て Windows 実機 (guest/netaddr.golden) で測った。どの関数も WSAStartup の前と WSACleanup の後にも同じに働く。
//! - バイト順の四つは最後のエラーを変えない。htons・ntohs は引数の下位の 16 ビットだけを見る。
//! - 住所の文字列の読み方と書き方は `sake-net-core` の address。読めなければ INADDR_NONE で、最後のエラーは変えない。
//! - NULL の inet_addr は INADDR_NONE で最後のエラーを WSAEFAULT にする。
//! - inet_ntoa はスレッドごとに一つの入れ物へ書いてその番地を返し、最後のエラーを 0 にする。
//! - WSASetLastError は最後のエラーをその値にする (SetLastError と同じ欄)。

use sake_num::{Absent, OrAbsent as _};
use kome::ThreadId;
use sake_net_core::address::{dotted, parsed, swapped_short};

use sake::win::args::{HostLong, HostShort, InAddr};
use sake::win::args::ErrorCode;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::ws2_32::cases::Ws2_32Case;
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::error::WinError;
use sake::win::leaf::Loans;
use crate::ws2_32::Ws2_32;
use sake::win::{Env, Reply, Windows, state};
use crate::ws2_32::needs;

/// バイト順と住所の文字列の関数。
pub static APIS: [Api; 7] = [
    api!(Ws2_32, "WSASetLastError", wsa_set_last_error),
    api!(Ws2_32, "htonl", swap_long),
    api!(Ws2_32, "htons", swap_short),
    api!(Ws2_32, "inet_addr", inet_addr),
    api!(Ws2_32, "inet_ntoa", inet_ntoa),
    api!(Ws2_32, "ntohl", swap_long),
    api!(Ws2_32, "ntohs", swap_short),
];

/// INADDR_NONE。
const INADDR_NONE: u32 = u32::MAX;
/// 読む文字列の上限 (これより長い文字列は測っていない)。
const TEXT_LIMIT: usize = 4096;
/// inet_ntoa の入れ物の大きさ ("255.255.255.255" と終わりの 0)。
const DOTTED: u32 = 16;

/// `htonl(値)`・`ntohl(値)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 四つのバイトを逆の順にした値。最後のエラーは変えない @test(sake::guests netaddr::the_default_host_matches_windows) @kani(ws2_byte_orders)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (HostLong,)) -> Result<Reply, End>)]
const fn swap_long(_: &mut Ctx<'_, '_, Ws2_32>, (value,): (HostLong,)) -> Result<Reply, End> {
    Ok(Reply::Return(value.0.swap_bytes()))
}

/// `htons(値)`・`ntohs(値)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 下位の 16 ビットの [`swapped_short`]。最後のエラーは変えない @test(sake::guests netaddr::the_default_host_matches_windows) @kani(ws2_byte_orders)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (HostShort,)) -> Result<Reply, End>)]
const fn swap_short(_: &mut Ctx<'_, '_, Ws2_32>, (value,): (HostShort,)) -> Result<Reply, End> {
    Ok(Reply::Return(swapped_short(value.0)))
}

/// `inet_addr(文字列)`。
///
/// # 契約
/// - 拒む: 読めないか [`TEXT_LIMIT`] を超える文字列は `Unsupported`
/// - 後: NULL は INADDR_NONE で最後のエラーを WSAEFAULT に、他は [`parsed`] の住所 (下位のバイトが最初の部品) か INADDR_NONE で最後のエラーは変えない @test(sake::guests netaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (Va,)) -> Result<Reply, End>)]
fn inet_addr(ctx: &mut Ctx<'_, '_, Ws2_32>, (text,): (Va,)) -> Result<Reply, End> {
    const API: &str = "inet_addr";
    if text.get() == 0 {
        return ctx.fail(WinError::WSA_FAULT, INADDR_NONE);
    }
    let text = abi::read_c_string(ctx.process(), ctx.env(), text, TEXT_LIMIT).or_unsupported(API, Ws2_32Case::UnreadableAddressText)?;
    let text = text.ok_or(unsupported(API, Ws2_32Case::LongAddressText))?;
    Ok(Reply::Return(parsed(&text).map(u32::swap_bytes).absent(Absent::Windows("netaddr"), INADDR_NONE)))
}

/// `inet_ntoa(住所)`。
///
/// # 契約
/// - 拒む: スレッドの入れ物をヒープから取れなければ `Unsupported`
/// - 後: 呼び出したスレッドの入れ物 (初めてなら作る) へ [`dotted`] を書いてその番地を返し、最後のエラーを 0 にする @test(sake::guests netaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (InAddr,)) -> Result<Reply, End>)]
fn inet_ntoa(ctx: &mut Ctx<'_, '_, Ws2_32>, (address,): (InAddr,)) -> Result<Reply, End> {
    const API: &str = "inet_ntoa";
    let place = thread_text(ctx, API)?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(place), &dotted(address.0)).or_unsupported(API, Ws2_32Case::TextBufferFreed)?;
    ctx.fail(WinError::SUCCESS, place)
}

/// 呼び出したスレッドの inet_ntoa の入れ物 (無ければプロセスのヒープから取って覚える)。
///
/// # 契約
/// - 拒む: ヒープから取れなければ `Unsupported`
/// - 後: スレッドの続く間は同じ [`DOTTED`] バイトのブロック @test(sake::guests netaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープの領域を足す途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, &str) -> Result<u32, End>)]
fn thread_text(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str) -> Result<u32, End> {
    let thread = ctx.thread();
    if let Some(place) = ctx.dll().texts.get(&thread) {
        return Ok(*place);
    }
    let place = ctx.heap_alloc(DOTTED)?.ok_or(unsupported(api, Ws2_32Case::HeapExhausted))?;
    ctx.dll_mut().texts.insert(thread, place);
    Ok(place)
}

/// 終わったスレッド `thread` の inet_ntoa の入れ物をプロセスのヒープへ返す。前にゲストが解放していれば、ヒープは変わらない。
///
/// # Errors
///
/// ws2_32 の状態を渡されていない。
pub(super) fn thread_ended(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<(), End> {
    let process = win.process();
    let (ws2, net, _) = Ws2_32::lend(loans, process).ok_or(state("ws2_32 の状態"))?;
    net.blocked.remove(&(process, thread));
    if let Some(bell) = ws2.bell_left(thread) {
        env.kernel.release_object(process, bell)?;
    }
    if let Some(place) = ws2.text_left(thread) {
        win.free_process_block(place);
    }
    Ok(())
}

/// `WSASetLastError(値)`。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: 呼び出したスレッドの最後のエラーは `error` @test(sake::guests netaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (ErrorCode,)) -> Result<Reply, End>)]
fn wsa_set_last_error(ctx: &mut Ctx<'_, '_, Ws2_32>, (error,): (ErrorCode,)) -> Result<Reply, End> {
    needs::set_error_number(ctx, error.0)?;
    Ok(Reply::Return(0))
}
