//! kernel.appcore の方針の関数の行。処理と決まりは [`sake_kernel32_core::appcore`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_kernel32_core::appcore::app_policy;

use crate::appcore::Appcore;

/// 方針の関数。
pub static APIS: [Api; 2] = [
    api!(Appcore, "AppPolicyGetThreadInitializationType", pure(memory) app_policy),
    api!(Appcore, "AppPolicyGetProcessTerminationMethod", pure(memory) app_policy),
];

/// 呼んだプロセスのメモリ。
fn memory<'a>(ctx: &'a mut Ctx<'_, '_, Appcore>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
