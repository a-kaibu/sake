//! 重ねるウィンドウの指定の関数の表 ([`sake_user32_core::layered`])。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest as Caller;
use sake_user32_core::layered::{self, Reading, Setting, Table};
use sake_user32_core::stray::Strays;

use crate::User;

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "SetLayeredWindowAttributes", pure(setting) layered::set_attributes),
    row!(User32, "GetLayeredWindowAttributes", pure(reading) layered::get_attributes),
];

fn setting<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Setting<'a> {
    let thread = ctx.at().thread;
    let (user, gdi, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Setting { windows: &mut user.windows, strays, thread, surfaces: &mut gdi.windows, viewer: env.viewer() }
}

fn reading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Reading<'a> {
    let (thread, process) = (ctx.at().thread, ctx.process());
    let (user, gdi, _, env) = ctx.layers();
    let table = Table { windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows }, thread };
    Reading { table, surfaces: &gdi.windows, guest: Caller::new(env, process) }
}
