//! 利用者のプロキシの設定 (winhttp の `WinHttpGetIEProxyConfigForCurrentUser`)。
//!
//! Windows 実機 (808、guest/netmisc.golden の proxy.*) で測った: 設定を変えていない利用者では自動検出が TRUE、三つの
//! 文字列は NULL で、最後のエラーは 0 になる。NULL の受け取り先は FALSE と ERROR_INVALID_PARAMETER。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::cases::WinhttpCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::winhttp::Winhttp;

/// プロキシの設定の関数。
pub static APIS: [Api; 1] = [
    api!(Winhttp, "WinHttpGetIEProxyConfigForCurrentUser", win_http_get_ie_proxy_config_for_current_user, loads Proxy),
];

/// WINHTTP_CURRENT_USER_IE_PROXY_CONFIG の語: 自動検出、自動設定の URL、プロキシ、例外の一覧。
const UNCHANGED: [u32; 4] = [TRUE, 0, 0, 0];

/// 語の並び `words` のメモリの並び。
///
/// # 契約
/// - 後: 各語のリトルエンディアンの並び @kani(winhttp_config_bytes)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn([u32; _]) -> [u8; _])]
const fn layout(words: [u32; 4]) -> [u8; 16] {
    let [detect, url, proxy, bypass] = words;
    let [a, b, c, d] = detect.to_le_bytes();
    let [e, f, g, h] = url.to_le_bytes();
    let [i, j, k, l] = proxy.to_le_bytes();
    let [m, n, o, p] = bypass.to_le_bytes();
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// `WinHttpGetIEProxyConfigForCurrentUser(受け取り先)`。
///
/// # 契約
/// - 拒む: NULL でなく書けない受け取り先 (Windows で測っていない) は `Unsupported`
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE。他は設定を変えていない利用者の [`UNCHANGED`] を書き、最後のエラーを 0 にして TRUE @test(sake::guests netmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winhttp>, (u32,)) -> Result<Reply, End>)]
fn win_http_get_ie_proxy_config_for_current_user(ctx: &mut Ctx<'_, '_, Winhttp>, (config,): (u32,)) -> Result<Reply, End> {
    if config == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(config), &layout(UNCHANGED)).or_unsupported("WinHttpGetIEProxyConfigForCurrentUser", WinhttpCase::UnwritableConfig)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
