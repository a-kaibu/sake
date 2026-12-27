//! DDEML の関数。処理は [`sake_user32_core::dde`]。
//!
//! 最初の実体を作る DdeInitialize は、プロセスで最初の GetSystemMetrics の準備を済ませる (guest/dde5.golden)。

use sake::end::End;
use sake::guest::{Ptr, Va};
use sake::win::api::Api;
use sake::win::args::{Flags, Handle, Number};
use sake::win::ctx::Ctx;
use sake::win::step::{Answer, Guest, Halt, concluded};
use sake::win::Reply;
use sake_user32_core::dde::calls::{self, Strings, View};

use crate::User;

/// 関数の表。
pub static APIS: [Api; 13] = [
    row!(User32, "DdeInitializeA", portable initialize_a, crate::frame::FirstUse::Metrics),
    row!(User32, "DdeInitializeW", portable initialize_w, crate::frame::FirstUse::Metrics),
    row!(User32, "DdeUninitialize", portable uninitialize, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeGetLastError", portable last_error, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeCreateStringHandleA", portable create_a, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeCreateStringHandleW", portable create_w, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeQueryStringA", portable query_a, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeQueryStringW", portable query_w, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeFreeStringHandle", portable free, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeKeepStringHandle", portable keep, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeCmpStringHandles", portable compare, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeConnect", portable connect, crate::frame::FirstUse::BOTH),
    row!(User32, "DdeNameService", portable name_service, crate::frame::FirstUse::BOTH),
];

/// DDEML の状態とメモリを借りて処理 `handler` を呼ぶ。
fn run<A>(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handler: impl FnOnce(View<'_>, A) -> Result<Answer, Halt>, args: A) -> Result<Reply, End> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    let outcome = handler(View { dde: &mut user.dde, thread, guest: Guest::new(env, process) }, args);
    concluded(ctx, api, outcome)
}

const fn strings(ctx: &Ctx<'_, '_, User>, wide: bool) -> Strings {
    Strings { wide, page: ctx.core().code_page }
}

/// DdeInitialize。最初の実体を作ると (最後のエラーを 0 にする答え)、GetSystemMetrics の準備が済む。
fn initialize(ctx: &mut Ctx<'_, '_, User>, api: &'static str, args: (Va, Ptr, Flags, Number)) -> Result<Reply, End> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    let outcome = calls::initialize(View { dde: &mut user.dde, thread, guest: Guest::new(env, process) }, args);
    if matches!(&outcome, Ok(answer) if answer.error.is_some()) {
        ctx.dll_mut().local.metrics.done(false);
    }
    concluded(ctx, api, outcome)
}

fn initialize_a(ctx: &mut Ctx<'_, '_, User>, args: (Va, Ptr, Flags, Number)) -> Result<Reply, End> {
    initialize(ctx, "DdeInitializeA", args)
}

fn initialize_w(ctx: &mut Ctx<'_, '_, User>, args: (Va, Ptr, Flags, Number)) -> Result<Reply, End> {
    initialize(ctx, "DdeInitializeW", args)
}

fn uninitialize(ctx: &mut Ctx<'_, '_, User>, args: (Number,)) -> Result<Reply, End> {
    run(ctx, "DdeUninitialize", calls::uninitialize, args)
}

fn last_error(ctx: &mut Ctx<'_, '_, User>, args: (Number,)) -> Result<Reply, End> {
    run(ctx, "DdeGetLastError", calls::last_error, args)
}

fn create_a(ctx: &mut Ctx<'_, '_, User>, args: (Number, Va, Flags)) -> Result<Reply, End> {
    let strings = strings(ctx, false);
    run(ctx, "DdeCreateStringHandleA", |view, args| calls::create(view, strings, args), args)
}

fn create_w(ctx: &mut Ctx<'_, '_, User>, args: (Number, Va, Flags)) -> Result<Reply, End> {
    let strings = strings(ctx, true);
    run(ctx, "DdeCreateStringHandleW", |view, args| calls::create(view, strings, args), args)
}

fn query_a(ctx: &mut Ctx<'_, '_, User>, args: (Number, Handle, Va, Number, Flags)) -> Result<Reply, End> {
    let strings = strings(ctx, false);
    run(ctx, "DdeQueryStringA", |view, args| calls::query(view, strings, args), args)
}

fn query_w(ctx: &mut Ctx<'_, '_, User>, args: (Number, Handle, Va, Number, Flags)) -> Result<Reply, End> {
    let strings = strings(ctx, true);
    run(ctx, "DdeQueryStringW", |view, args| calls::query(view, strings, args), args)
}

fn free(ctx: &mut Ctx<'_, '_, User>, args: (Number, Handle)) -> Result<Reply, End> {
    run(ctx, "DdeFreeStringHandle", calls::free, args)
}

fn keep(ctx: &mut Ctx<'_, '_, User>, args: (Number, Handle)) -> Result<Reply, End> {
    run(ctx, "DdeKeepStringHandle", calls::keep, args)
}

fn compare(ctx: &mut Ctx<'_, '_, User>, args: (Handle, Handle)) -> Result<Reply, End> {
    run(ctx, "DdeCmpStringHandles", calls::compare, args)
}

fn connect(ctx: &mut Ctx<'_, '_, User>, args: (Number, Handle, Handle, Va)) -> Result<Reply, End> {
    run(ctx, "DdeConnect", calls::connect, args)
}

fn name_service(ctx: &mut Ctx<'_, '_, User>, args: (Number, Handle, Handle, Flags)) -> Result<Reply, End> {
    run(ctx, "DdeNameService", calls::name_service, args)
}
