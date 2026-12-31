//! [`sake_user32_core::clipask`] に貸す状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest as Caller;
use sake_user32_core::clipask::{Opening, ListView, ListenerView, NameView, View};
use sake_user32_core::stray::Strays;

use crate::User;

pub(super) fn board<'a>(ctx: &'a Ctx<'_, '_, User>) -> View<'a> {
    View { board: &ctx.dll().clipboard, thread: ctx.thread() }
}

pub(super) fn list<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> ListView<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    ListView { board: &user.clipboard, guest: Caller::new(env, process) }
}

pub(super) fn names<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> NameView<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    NameView { atoms: &user.atoms, guest: Caller::new(env, process) }
}

/// `OpenClipboard` の借りる状態。
pub(super) fn opening<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Opening<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    Opening { board: &mut user.clipboard, windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows }, thread }
}

pub(super) fn listeners<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> ListenerView<'a> {
    let user = ctx.dll_mut();
    ListenerView {
        board: &mut user.clipboard,
        windows: &user.windows,
        strays: Strays { combo: &user.inherited, ime: &user.ime_windows },
    }
}
