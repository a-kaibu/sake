//! 点の下の子の関数の表。関数は [`sake_user32_core::childpoint`] にある。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_user32_core::childpoint::{View, child_window_from_point, child_window_from_point_ex, real_child_window_from_point};
use sake_user32_core::stray::Strays;

use crate::desktop::{DESKTOP, desktop_rect};
use crate::frame::FirstUse;
use crate::{Hwnd, User};

/// 点の下の子の関数。
pub static APIS: [Api; 3] = [
    row!(User32, "ChildWindowFromPoint", narrow pure(view) child_window_from_point, FirstUse::UNMEASURED),
    row!(User32, "ChildWindowFromPointEx", narrow pure(view) child_window_from_point_ex, FirstUse::UNMEASURED),
    row!(User32, "RealChildWindowFromPoint", narrow pure(view) real_child_window_from_point, FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a Ctx<'_, '_, User>) -> View<'a> {
    let user = ctx.dll();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    let desktop_rect = desktop_rect(user.desktop.screen());
    View { windows: &user.windows, strays, controls: &user.roles, desktop: Hwnd(DESKTOP), desktop_rect }
}
