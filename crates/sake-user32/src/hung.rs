//! 応えないウィンドウの判定の表。関数は [`sake_user32_core::hung::calls`] にある。

use sake::win::api::Api;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::hung::calls::{View, is_hung_app_window};
use sake_user32_core::stray::Strays;

use crate::User;
use crate::desktop::DESKTOP;
use crate::frame::FirstUse;

pub use sake_user32_core::hung::Read;

/// 応えないウィンドウの関数。
pub static APIS: [Api; 1] = [row!(User32, "IsHungAppWindow", narrow pure(view) is_hung_app_window, FirstUse::UNMEASURED)];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { windows: &user.windows, strays, desktop: Hwnd(DESKTOP), reads: &user.queues, now: env.kernel.now() }
}
