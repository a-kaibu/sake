//! winhttp のプロキシの設定の関数の行。処理と決まりは [`sake_wininet_core::proxy`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_wininet_core::proxy::ie_proxy_config;

use crate::winhttp::Winhttp;

/// プロキシの設定の関数。
pub static APIS: [Api; 1] = [
    api!(Winhttp, "WinHttpGetIEProxyConfigForCurrentUser", pure(memory) ie_proxy_config, loads Proxy),
];

/// 呼んだプロセスのメモリ。
fn memory<'a>(ctx: &'a mut Ctx<'_, '_, Winhttp>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
