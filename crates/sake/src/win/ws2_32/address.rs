//! バイト順と IPv4 の住所の文字列 (ws2_32 の `htonl`・`htons`・`ntohl`・`ntohs`・`inet_addr`・`inet_ntoa`) と `WSASetLastError`。
//!
//! 全て Windows 実機 (guest/netaddr.golden) で測った。どの関数も WSAStartup の前と WSACleanup の後にも同じに働く。
//! - バイト順の四つは最後のエラーを変えない。htons・ntohs は引数の下位の 16 ビットだけを見る。
//! - inet_addr は 1 つから 4 つの部品を `.` で区切った住所を読む。部品は十進、`0` に数字が続けば八進、`0x`・`0X` なら
//!   十六進で、最後の部品が残りのバイトを全て持つ ([`joined`])。住所の後は終わりか空白 (0x09-0x0D と 0x20) で、空白の後は何でも
//!   良い。前の空白は受けない。空白一つだけの文字列は 0。他は INADDR_NONE で、最後のエラーは変えない。
//! - 部品の値は 32 ビットであふれても、一桁を足した値が前の値より小さくなったときだけ断る。小さくならなければあふれた値を
//!   使う (`0x123456789` は 0x23456789、`9999999999` は 0x540BE3FF)。
//! - NULL の inet_addr は INADDR_NONE で最後のエラーを WSAEFAULT にする。
//! - inet_ntoa はスレッドごとに一つの入れ物へ書いてその番地を返し、最後のエラーを 0 にする。
//! - WSASetLastError は最後のエラーをその値にする (SetLastError と同じ欄)。

use kome::ThreadId;

use crate::win::args::{HostLong, HostShort, InAddr};
use crate::win::args::{ErrorCode};
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ws2_32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::ws2_32::Ws2_32;
use crate::win::{Reply, ws2_32::needs};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// バイト順と住所の文字列の関数。
pub static APIS: [Api; 7] = [
    api!(Ws2_32, "WSASetLastError", typed wsa_set_last_error),
    api!(Ws2_32, "htonl", typed swap_long),
    api!(Ws2_32, "htons", typed swap_short),
    api!(Ws2_32, "inet_addr", typed inet_addr),
    api!(Ws2_32, "inet_ntoa", typed inet_ntoa),
    api!(Ws2_32, "ntohl", typed swap_long),
    api!(Ws2_32, "ntohs", typed swap_short),
];

/// INADDR_NONE。
const INADDR_NONE: u32 = u32::MAX;
/// 読む文字列の上限 (これより長い文字列は測っていない)。
const TEXT_LIMIT: usize = 4096;
/// inet_ntoa の入れ物の大きさ ("255.255.255.255" と終わりの 0)。
const DOTTED: u32 = 16;

/// `value` の下位の 16 ビットのバイトを入れ替えた値。
///
/// # 契約
/// - 後: 下位の 2 バイトを入れ替えた 16 ビットの値 (上位の 16 ビットは答えに出ない) @kani(ws2_byte_orders)
///
/// 篩型で絞らない: 語はどの値でも (入れ替えるだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn swapped_short(value: u32) -> u32 {
    let [low, high, ..] = value.to_le_bytes();
    u32::from_le_bytes([high, low, 0, 0])
}

/// 部品の終わりの後に続いて良い字 (`isspace` の空白) か。
///
/// # 契約
/// - 後: 0x09 から 0x0D と 0x20 だけが真 (guest/netaddr.golden の space.after) @test(addresses_match_the_windows_grid) @kani(ws2_address_ends)
///
/// 篩型で絞らない: 字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8) -> bool)]
const fn ends_address(unit: u8) -> bool {
    matches!(unit, 0x09..=0x0D | 0x20)
}

/// 部品 `text[at..]` の基数と、数字の始まる位置。
///
/// # 契約
/// - 後: `0x`・`0X` なら 16 とその後ろ、`0` に十進の数字が続けば 8 と `0` の後ろ、他は 10 と `at` @kani(ws2_address_field)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は字が無いのと同じ)
#[flux_rs::spec(fn(&[u8], usize) -> (u32, usize))]
fn radix(text: &[u8], at: usize) -> (u32, usize) {
    if text.get(at) != Some(&b'0') {
        return (10, at);
    }
    match text.get(at.saturating_add(1)) {
        Some(b'x' | b'X') => (16, at.saturating_add(2)),
        Some(b'0'..=b'9') => (8, at.saturating_add(1)),
        _ => (10, at),
    }
}

/// `text[at..]` の部品の値と、その後ろの位置。
///
/// # 契約
/// - 拒む: 数字が一つも無いか、一桁を足した値が前の値より小さくなれば `None`
/// - 後: 基数の数字が続く限りを読んだ、32 ビットで折り返した値 @test(addresses_match_the_windows_grid) @kani(ws2_address_field)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は字が無いのと同じ)
#[flux_rs::spec(fn(&[u8], usize) -> Option<(u32, usize)>)]
fn field(text: &[u8], at: usize) -> Option<(u32, usize)> {
    let (base, start) = radix(text, at);
    let mut value = 0u32;
    let mut end = start;
    while let Some(digit) = text.get(end).and_then(|unit| char::from(*unit).to_digit(base)) {
        let next = value.wrapping_mul(base).wrapping_add(digit);
        if next < value {
            return None;
        }
        value = next;
        end = end.saturating_add(1);
    }
    (end != start).then_some((value, end))
}

/// `count` 個の部品 `fields` をつないだ住所 (上位のバイトが最初の部品)。
///
/// # 契約
/// - 拒む: 最後でない部品が 255 を超えるか、最後の部品が残りのバイトに収まらなければ `None`
/// - 後: 最後でない部品は一バイトずつ上から、最後の部品は残りのバイトを全て使う @kani(ws2_address_joined)
///
/// 篩型で絞らない: 部品の値と数はどれでも (収まらなければ `None`)
#[flux_rs::spec(fn([u32; 4], usize) -> Option<u32>)]
const fn joined(fields: [u32; 4], count: usize) -> Option<u32> {
    let [a, b, c, d] = fields;
    let (heads, tail, bits) = match count {
        1 => ([0, 0, 0], a, 32u32),
        2 => ([a, 0, 0], b, 24),
        3 => ([a, b, 0], c, 16),
        4 => ([a, b, c], d, 8),
        _ => return None,
    };
    let [first, second, third] = heads;
    if first > 0xFF || second > 0xFF || third > 0xFF || (bits < 32 && tail >> bits != 0) {
        return None;
    }
    Some(first << 24 | second << 16 | third << 8 | tail)
}

/// 文字列 `text` (終わりの 0 を含まない) の IPv4 の住所 (上位のバイトが最初の部品)。
///
/// # 契約
/// - 拒む: 住所として読めなければ `None`
/// - 後: 空白一つだけなら 0、他は `.` で区切った 1 つから 4 つの部品の [`joined`] で、後は終わりか空白 @test(addresses_match_the_windows_grid) @test(every_octet_reads_back)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<u32>)]
fn parsed(text: &[u8]) -> Option<u32> {
    if text == b" " {
        return Some(0);
    }
    let mut fields = [0u32; 4];
    let mut count = 0usize;
    let mut at = 0usize;
    loop {
        let (value, end) = field(text, at)?;
        *fields.get_mut(count)? = value;
        count = count.saturating_add(1);
        match text.get(end) {
            Some(b'.') => at = end.saturating_add(1),
            Some(unit) if !ends_address(*unit) => return None,
            _ => return joined(fields, count),
        }
    }
}

/// 一バイト `octet` の十進の字 (百・十・一の位) と、使う桁の数。
///
/// # 契約
/// - 後: 先頭の 0 の無い十進の字が後ろの `桁の数` 個に並ぶ @kani(ws2_octet_digits)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[flux_rs::spec(fn(u8) -> ([u8; 3], usize))]
const fn octet_digits(octet: u8) -> ([u8; 3], usize) {
    let used = match octet {
        0..=9 => 1,
        10..=99 => 2,
        100..=255 => 3,
    };
    ([(octet / 100).saturating_add(b'0'), (octet / 10 % 10).saturating_add(b'0'), (octet % 10).saturating_add(b'0')], used)
}

/// 住所 `address` (下位のバイトが最初の部品) の `a.b.c.d` と終わりの 0。
///
/// # 契約
/// - 後: 四つのバイトの先頭の 0 の無い十進を `.` で区切り、終わりの 0 を足した [`DOTTED`] バイト以下の列 @test(sake::guests netaddr::the_default_host_matches_windows) @test(every_octet_reads_back)
///
/// 篩型で絞らない: 住所はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32) -> Vec<u8>)]
fn dotted(address: u32) -> Vec<u8> {
    let mut text = Vec::new();
    for octet in address.to_le_bytes() {
        if !text.is_empty() {
            text.push(b'.');
        }
        let (digits, used) = octet_digits(octet);
        text.extend(digits.iter().skip(digits.len().saturating_sub(used)));
    }
    text.push(0);
    text
}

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
    Ok(Reply::Return(parsed(&text).map_or(INADDR_NONE, u32::swap_bytes)))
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
    let place = needs::heap_alloc(ctx, DOTTED)?.ok_or(unsupported(api, Ws2_32Case::HeapExhausted))?;
    ctx.dll_mut().texts.insert(thread, place);
    Ok(place)
}

/// 終わったスレッド `thread` の inet_ntoa の入れ物をプロセスのヒープへ返す。
///
/// # 契約
/// - 後: スレッドの入れ物は無い。前にゲストが解放していれば、ヒープは変えない @test(an_ended_thread_gives_its_text_back)
/// - 変える: ws2, kernel32
pub(in crate::win) fn thread_exited(ws2: &mut Ws2_32, kernel32: &mut Kernel32, thread: ThreadId) {
    if let Some(place) = ws2.texts.remove(&thread) {
        needs::heap_free(kernel32, place);
    }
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
