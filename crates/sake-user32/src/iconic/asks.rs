//! OpenIcon と CloseWindow の借りる状態と、頼みの果たし方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::TRUE;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::iconic::operations::{Iconize, Iconizing};
use sake_user32_core::stray::Strays;

use super::{After, Order, minimize, restore};
use crate::User;

/// OpenIcon と CloseWindow の借りる状態。
pub(super) fn iconizing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Iconizing<'a> {
    let (thread, user) = (ctx.thread(), ctx.dll());
    Iconizing { windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows }, iconics: &user.iconics, thread }
}

impl Carry<User> for Iconize {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let api = keep.api();
        match self {
            Iconize::Restore(hwnd) => restore(ctx, api, hwnd, TRUE).map(Carried::Later),
            Iconize::Minimize(hwnd) => minimize(ctx, api, hwnd, (Order::Kept, After::Active), (TRUE, None)).map(Carried::Later),
        }
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("最小化と元に戻す列は、アイコンの処理に戻らない"))
    }
}
