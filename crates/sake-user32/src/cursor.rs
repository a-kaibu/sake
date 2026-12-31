//! カーソルの関数の表の行と借りる状態。表と処理は [`sake_user32_core::cursors`]。カーソルの形は覚えるが、ホストの画面のポインタには映さない。

use sake_user32_core::cursorcalls;
use sake_user32_core::cursors::calls::{self, Choosing, Creating};
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::step::Guest;

use sake::win::api::Api;

pub use sake_user32_core::cursors::{ARROW, Cursor, Cursors, Hcursor, IconSize, Mono, Picture, Usage, Xor, icon_usage};

/// カーソルの関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CreateCursor", narrow pure(creating) calls::create_cursor, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "ShowCursor", pure(shown) cursorcalls::show_cursor),
    row!(User32, "DestroyCursor", pure(choosing) calls::destroy_cursor),
    row!(User32, "GetCursor", narrow pure(current) cursorcalls::get_cursor, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetCursor", pure(choosing) calls::set_cursor, crate::frame::FirstUse::CALLED),
    row!(User32, "PtInRect", narrow pure(crate::input::api::asked::guest) sake_user32_core::inputask::pt_in_rect, crate::frame::FirstUse::UNMEASURED),
];

/// CreateCursor の借りる状態。
pub(super) fn creating<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Creating<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    Creating { cursors: &mut user.cursors, guest: Guest::new(env, process) }
}

/// DestroyCursor と SetCursor の借りる状態。
fn choosing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Choosing<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    Choosing { cursors: &mut user.cursors, classes: &user.local.classes, shared: super::icons::shared_icons_and_cursors().cursors, thread }
}

/// ShowCursor の変える、呼んだスレッドの表示の数。
fn shown<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> &'a mut i32 {
    let thread = ctx.at().thread;
    let (user, _, _, _) = ctx.layers();
    user.cursors.shown_mut(thread)
}

/// GetCursor の答える、呼んだスレッドの今のカーソル。
fn current(ctx: &mut Ctx<'_, '_, User>) -> Option<u32> {
    let thread = ctx.at().thread;
    let (user, _, _, _) = ctx.layers();
    user.cursors.of(thread).map(|cursor| cursor.0)
}
