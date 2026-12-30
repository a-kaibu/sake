//! 利用者のプロキシの設定 (winhttp の `WinHttpGetIEProxyConfigForCurrentUser`)。
//!
//! Windows 実機 (808、guest/netmisc.golden の proxy.*) で測った: 設定を変えていない利用者では自動検出が TRUE、三つの
//! 文字列は NULL で、最後のエラーは 0 になる。NULL の受け取り先は FALSE と ERROR_INVALID_PARAMETER。

use sake::end::End;
use sake::guest::host_len;
use sake::win::portable::IeProxyOut;
use sake::win::word::Word;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api};
use crate::winhttp::cases::WinhttpCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::winhttp::Winhttp;

/// プロキシの設定の関数。
pub static APIS: [Api; 1] = [
    api!(Winhttp, "WinHttpGetIEProxyConfigForCurrentUser", portable win_http_get_ie_proxy_config_for_current_user, loads Proxy),
];

/// `WinHttpGetIEProxyConfigForCurrentUser(受け取り先)`。
///
/// # 契約
/// - 拒む: NULL でなく書けない受け取り先 (Windows で測っていない) は `Unsupported`
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE。他は設定を変えていない利用者の自動検出の TRUE (x64 は後の詰め物も 0) と NULL の三つの番地を書き、最後のエラーを 0 にして TRUE @test(sake::guests netmisc::the_default_host_matches_windows) @test(sake::guests x64sidedlls::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winhttp>, (IeProxyOut,)) -> Result<Reply, End>)]
fn win_http_get_ie_proxy_config_for_current_user(ctx: &mut Ctx<'_, '_, Winhttp>, (config,): (IeProxyOut,)) -> Result<Reply, End> {
    const API: &str = "WinHttpGetIEProxyConfigForCurrentUser";
    let (at, width) = (config.at(), config.width());
    if at.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let mut detect = TRUE.to_le_bytes().to_vec();
    detect.resize(host_len(width.size()), 0);
    abi::write_bytes(ctx.process(), ctx.env(), at, &detect).or_unsupported(API, WinhttpCase::UnwritableConfig)?;
    let null = vec![0; host_len(width.size())];
    let strings = match width {
        Word::Narrow => [at.wrapping_add(4), at.wrapping_add(8), at.wrapping_add(12)],
        Word::Wide => [at.wrapping_add(8), at.wrapping_add(16), at.wrapping_add(24)],
    };
    for place in strings {
        abi::write_bytes(ctx.process(), ctx.env(), place, &null).or_unsupported(API, WinhttpCase::UnwritableConfig)?;
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}
