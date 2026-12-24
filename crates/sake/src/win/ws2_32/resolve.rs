//! 名前から住所を引く関数 (ws2_32 の `getaddrinfo`)。
//!
//! sake の機械には名前を引く相手 (DNS) がいない。よその機械の名前は、Windows 実機で誰も答えない名前 (guest/netname.golden) と
//! 同じに、WSAHOST_NOT_FOUND を返して最後のエラーにもし、出力先へ NULL を書く。WSAStartup の前と最後の WSACleanup の後は
//! WSANOTINITIALISED で、出力先は変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Ansi, TextIn};
use crate::win::cases::Ws2_32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ws2_32::Ws2_32;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 名前から住所を引く関数。
pub static APIS: [Api; 1] = [
    api!(Ws2_32, "getaddrinfo", getaddrinfo, loads Unmeasured),
];

/// 読む名前の上限 (NI_MAXHOST)。
const NAME_LIMIT: usize = 1025;

/// 名前 `name` が、よその機械の名前か。
///
/// # 契約
/// - 後: 英数字と `-` の、空でない部分を二つ以上 `.` でつなぎ、最後の部分が数字だけでも `localhost` でもないものだけが真。数の住所とこの機械の名前は偽 @test(only_names_of_other_machines_are_elsewhere)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn elsewhere(name: &[u8]) -> bool {
    let mut last: &[u8] = &[];
    let mut parts = 0usize;
    for part in name.split(|unit| *unit == b'.') {
        if part.is_empty() || !part.iter().all(|unit| unit.is_ascii_alphanumeric() || *unit == b'-') {
            return false;
        }
        parts = parts.saturating_add(1);
        last = part;
    }
    parts >= 2 && !last.iter().all(u8::is_ascii_digit) && !last.eq_ignore_ascii_case(b"localhost")
}

/// 引き方 (ADDRINFOA の八つの語) `hints` を測ったか。
///
/// # 契約
/// - 後: 旗も住所も無く、家族を問わない TCP・UDP・全てか、IPv4 の TCP だけが真 @test(sake::guests netname::the_default_host_matches_windows) @kani(ws2_resolve_hints)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 8]) -> bool)]
const fn measured(hints: [u32; 8]) -> bool {
    matches!(hints, [0, 0, 0..=2, 0, 0, 0, 0, 0] | [0, 2, 1, 6, 0, 0, 0, 0])
}

/// `getaddrinfo(名前, 口, 引き方, 出力先)`。
///
/// # 契約
/// - 拒む: 名前の無い、よその機械の名前でない、測っていない引き方か、読み書きできない番地は `Unsupported`
/// - 後: 始めていなければ WSANOTINITIALISED (出力先は変えない)、始めていれば出力先へ NULL を書いて WSAHOST_NOT_FOUND を返し、どちらも最後のエラーにもする @test(sake::guests netname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ws2_32>, (TextIn<Ansi>, TextIn<Ansi>, Va, Va)) -> Result<Reply, End>)]
fn getaddrinfo(ctx: &mut Ctx<'_, '_, Ws2_32>, (name, _service, hints, found): (TextIn<Ansi>, TextIn<Ansi>, Va, Va)) -> Result<Reply, End> {
    const API: &str = "getaddrinfo";
    if name.va().get() == 0 {
        return Err(unsupported(API, Ws2_32Case::ResolveOwnName));
    }
    let name = abi::read_c_string(ctx.process(), ctx.env(), name.va(), NAME_LIMIT).or_unsupported(API, Ws2_32Case::ResolveBadPointer)?;
    if !name.is_some_and(|name| elsewhere(&name)) {
        return Err(unsupported(API, Ws2_32Case::ResolveOwnName));
    }
    let hints = if hints.get() == 0 { [0; 8] } else { abi::read_value(ctx.process(), ctx.env(), hints).or_unsupported(API, Ws2_32Case::ResolveBadPointer)? };
    if !measured(hints) {
        return Err(unsupported(API, Ws2_32Case::ResolveHints));
    }
    if ctx.dll().started == 0 {
        return ctx.fail(WinError::WSA_NOT_INITIALISED, WinError::WSA_NOT_INITIALISED.number());
    }
    abi::write_u32(ctx.process(), ctx.env(), found, 0).or_unsupported(API, Ws2_32Case::ResolveBadPointer)?;
    ctx.fail(WinError::WSA_HOST_NOT_FOUND, WinError::WSA_HOST_NOT_FOUND.number())
}
