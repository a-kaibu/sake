//! 終了を止める理由の関数の表。関数は [`sake_user32_core::marks::shutdown`] にある。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::marks::shutdown::{View, shutdown_block_reason_create, shutdown_block_reason_destroy};
use sake_user32_core::stray::Strays;

use crate::User;
use crate::frame::FirstUse;

/// 終了を止める理由の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "ShutdownBlockReasonCreate", narrow pure(view) shutdown_block_reason_create, FirstUse::UNMEASURED),
    row!(User32, "ShutdownBlockReasonDestroy", narrow pure(view) shutdown_block_reason_destroy, FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { windows: &user.windows, strays, thread, marks: &mut user.marks, guest: Guest::new(env, process) }
}
