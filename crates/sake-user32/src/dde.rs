//! DDEML の関数。処理は [`sake_user32_core::dde`]。
//!
//! 最初の実体を作る DdeInitialize は、プロセスで最初の GetSystemMetrics の準備を済ませる (guest/dde5.golden)。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::dde::calls::{self, MetricsPreparation, View};

use crate::User;
use crate::frame::MetricsOnce;

impl MetricsPreparation for MetricsOnce {
    fn first_instance(&mut self) {
        self.done(false);
    }
}

/// DDEML の関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process, page) = (ctx.thread(), ctx.process(), ctx.core().code_page);
    let (user, _, _, env) = ctx.layers();
    View { dde: &mut user.dde, thread, guest: Guest::new(env, process), page, metrics: &mut user.local.metrics }
}

/// 関数の表。
pub static APIS: [Api; 13] = [
    row!(User32, "DdeInitializeA", pure(view) calls::initialize, crate::frame::FirstUse::Metrics),
    row!(User32, "DdeInitializeW", pure(view) calls::initialize, crate::frame::FirstUse::Metrics),
    row!(User32, "DdeUninitialize", pure(view) calls::uninitialize, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeGetLastError", pure(view) calls::last_error, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeCreateStringHandleA", pure(view) calls::create_a, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeCreateStringHandleW", pure(view) calls::create_w, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeQueryStringA", pure(view) calls::query_a, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeQueryStringW", pure(view) calls::query_w, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeFreeStringHandle", pure(view) calls::free, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeKeepStringHandle", pure(view) calls::keep, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeCmpStringHandles", pure(view) calls::compare, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeConnect", pure(view) calls::connect, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeNameService", pure(view) calls::name_service, crate::frame::FirstUse::BOTH),
];
