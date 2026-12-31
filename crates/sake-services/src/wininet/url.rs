//! URL の関数 (InternetCrackUrl・InternetCanonicalizeUrl)。計算は `sake-wininet-core`。

use sake_winapi::encoding::Encoding;
use sake::end::End;
use sake::win::Reply;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake::win::portable::UrlComponentsAt;
use sake::win::step::concluded;
use sake_winapi::guest::Guest;
use sake_wininet_core::canon::api::{Call as CanonCall, canonicalize_url};
use sake_wininet_core::crack::api::{Call, crack_url, scratch_size};

use crate::wininet::Wininet;
use sake_wininet_core::WininetCase;

/// URL の関数。
pub static APIS: [Api; 4] = [
    api!(Wininet, "InternetCrackUrlA", portable internet_crack_url_a),
    api!(Wininet, "InternetCrackUrlW", portable internet_crack_url_w),
    api!(Wininet, "InternetCanonicalizeUrlA", portable internet_canonicalize_url_a),
    api!(Wininet, "InternetCanonicalizeUrlW", portable internet_canonicalize_url_w),
];

/// `InternetCanonicalizeUrlA(URL, 入れ物, 文字の数, フラグ)`。
///
/// # 契約
/// - 後: [`canonicalize`] の通り @test(sake::guests canonurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, (Va, Va, Va, Flags)) -> Result<Reply, End>)]
fn internet_canonicalize_url_a(ctx: &mut Ctx<'_, '_, Wininet>, (url, buffer, length, Flags(flags)): (Va, Va, Va, Flags)) -> Result<Reply, End> {
    canonicalize(ctx, "InternetCanonicalizeUrlA", CanonCall { url, buffer, length, flags, kind: Encoding::Ansi })
}

/// `InternetCanonicalizeUrlW`。
///
/// # 契約
/// - 後: [`canonicalize`] の通り @test(sake::guests canonurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, (Va, Va, Va, Flags)) -> Result<Reply, End>)]
fn internet_canonicalize_url_w(ctx: &mut Ctx<'_, '_, Wininet>, (url, buffer, length, Flags(flags)): (Va, Va, Va, Flags)) -> Result<Reply, End> {
    canonicalize(ctx, "InternetCanonicalizeUrlW", CanonCall { url, buffer, length, flags, kind: Encoding::Wide })
}

/// 二つの関数の本体。
///
/// # 契約
/// - 後: `sake_wininet_core::canon::api::canonicalize_url` の通り @test(sake::guests canonurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, &str, CanonCall) -> Result<Reply, End>)]
fn canonicalize(ctx: &mut Ctx<'_, '_, Wininet>, api: &'static str, call: CanonCall) -> Result<Reply, End> {
    let process = ctx.core().process;
    let env = ctx.env();
    let outcome = canonicalize_url(Guest::new(env, process), call);
    concluded(ctx, api, outcome)
}

/// `InternetCrackUrlA(URL, 長さ, フラグ, URL_COMPONENTS)`。
///
/// # 契約
/// - 後: [`crack`] の通り @test(sake::guests crackurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, (Va, Capacity, Flags, UrlComponentsAt)) -> Result<Reply, End>)]
fn internet_crack_url_a(ctx: &mut Ctx<'_, '_, Wininet>, (url, Capacity(length), Flags(flags), parts): (Va, Capacity, Flags, UrlComponentsAt)) -> Result<Reply, End> {
    crack(ctx, "InternetCrackUrlA", Call { url, length, flags, parts: parts.at(), width: parts.width() }, false)
}

/// `InternetCrackUrlW`。
///
/// # 契約
/// - 後: [`crack`] の通り @test(sake::guests crackurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, (Va, Capacity, Flags, UrlComponentsAt)) -> Result<Reply, End>)]
fn internet_crack_url_w(ctx: &mut Ctx<'_, '_, Wininet>, (url, Capacity(length), Flags(flags), parts): (Va, Capacity, Flags, UrlComponentsAt)) -> Result<Reply, End> {
    crack(ctx, "InternetCrackUrlW", Call { url, length, flags, parts: parts.at(), width: parts.width() }, true)
}

/// 二つの関数の本体。A の関数がフラグと共にポインタを求めたときは、プロセスの入れ物に写しを置く。
///
/// # 契約
/// - 拒む: 入れ物をヒープから取れなければ `Unsupported`
/// - 後: `sake_wininet_core::crack::api::crack_url` の通り @test(sake::guests crackurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, &str, Call, bool) -> Result<Reply, End>)]
fn crack(ctx: &mut Ctx<'_, '_, Wininet>, api: &'static str, call: Call, wide: bool) -> Result<Reply, End> {
    let process = ctx.core().process;
    let needed = {
        let env = ctx.env();
        scratch_size(&mut Guest::new(env, process), call, wide)
    };
    let needed = match needed {
        Ok(needed) => needed,
        Err(halt) => return concluded(ctx, api, Err(halt)),
    };
    let place = match needed {
        None => None,
        Some(size) => Some(Va::new(scratch(ctx, api, size)?)),
    };
    let env = ctx.env();
    let outcome = crack_url(Guest::new(env, process), call, wide, place);
    concluded(ctx, api, outcome)
}

/// `size` バイト以上の入れ物。小さければ取り直す。
///
/// # 契約
/// - 拒む: ヒープから取れなければ `Unsupported`
/// - 後: 上の通り @test(sake::guests crackurl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Wininet>, &str, u32) -> Result<u32, End>)]
fn scratch(ctx: &mut Ctx<'_, '_, Wininet>, api: &'static str, size: u32) -> Result<u32, End> {
    if let Some((place, held)) = ctx.dll().scratch {
        if held >= size {
            return Ok(place);
        }
        // ゲストが前の入れ物を解放していれば、ヒープは変わらない
        let _freed = ctx.heap_free(place);
    }
    let place = ctx.heap_alloc(size)?.ok_or(unsupported(api, WininetCase::HeapExhausted))?;
    ctx.dll_mut().scratch = Some((place, size));
    Ok(place)
}
