//! [`sake_user32_core::inputask`] に貸す状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest as Caller;
use sake_geom::Point;
use sake_user32_core::inputask::{Active, Foreground};
use sake_user32_core::keys::Keys;

use crate::User;

pub(crate) fn key_state<'a>(ctx: &'a Ctx<'_, '_, User>) -> Option<&'a Keys> {
    ctx.dll().queues.get(&ctx.thread()).map(|queue| &queue.keys)
}

pub(crate) fn async_keys<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> &'a mut Keys {
    &mut ctx.dll_mut().desktop.keys
}

pub(crate) fn cursor<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> (Point<i32>, Caller<'a>) {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let at = user.desktop.cursor;
    (at, Caller::new(env, process))
}

pub(crate) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Caller<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Caller::new(env, process)
}

pub(crate) fn active<'a>(ctx: &'a Ctx<'_, '_, User>) -> Active<'a> {
    let thread = ctx.thread();
    let user = ctx.dll();
    Active { active: user.desktop.activation.active(), windows: &user.windows, thread }
}

pub(crate) fn foreground(ctx: &Ctx<'_, '_, User>) -> Foreground {
    let activation = &ctx.dll().desktop.activation;
    Foreground { coming: activation.coming().is_some(), focused: activation.focused(), front: activation.foreground() }
}
