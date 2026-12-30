//! [`sake_user32_core::windowstate`] に貸す状態。

use sake::win::ctx::Ctx;
use sake_user32_core::stray::Strays;
use sake_user32_core::windowstate::View;

use crate::{Hwnd, User};

pub(crate) fn window_state<'a>(ctx: &'a Ctx<'_, '_, User>) -> View<'a> {
    let thread = ctx.thread();
    let user = ctx.dll();
    View {
        windows: &user.windows,
        strays: Strays { combo: &user.inherited, ime: &user.ime_windows },
        ime: &user.ime_windows,
        ime_parent: user.ime_owner(thread),
        desktop: Hwnd(crate::desktop::DESKTOP),
        thread,
        menus: &user.bars,
    }
}
