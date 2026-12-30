//! [`sake_user32_core::menu::system::calls`] に貸す状態。

use sake::win::ctx::Ctx;
use sake_user32_core::menu::system::calls::{Asking, Removing};
use sake_user32_core::stray::Strays;

use crate::User;

pub(super) fn asking<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Asking<'a> {
    let user = ctx.dll_mut();
    Asking { windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows }, menus: &mut user.menus }
}

pub(super) fn removing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Removing<'a> {
    let user = ctx.dll_mut();
    Removing { menus: &mut user.menus, bars: &mut user.bars }
}
