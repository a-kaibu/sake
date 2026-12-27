//! FlashWindow と FlashWindowEx。処理は [`sake_user32_core::flash`] (Windows 実機 guest/flashw.golden・flashex.golden・
//! flashex2.golden・flashmore.golden・flashoff.golden)。点滅の一打ちはウィンドウのスレッドがメッセージを取り出すときに打つ。

use kome::{Instant, ThreadId};
use sake::win::api::Api;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::flash::Seen;
use sake_user32_core::flash::calls::{FlashWindow, FlashWindowEx, Flasher};

use crate::User;

/// 点滅の関数。
pub static APIS: [Api; 2] = [row!(User32, "FlashWindow", step(flasher) FlashWindow), row!(User32, "FlashWindowEx", step(flasher) FlashWindowEx)];

/// 点滅の関数の借りる状態。
fn flasher<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Flasher<'a> {
    let (now, process) = (ctx.now(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    Flasher { flashes: &mut user.flashes, windows: &user.windows, active: user.desktop.activation.foreground(), now, guest: Guest::new(env, process) }
}

/// スレッド `thread` の、時刻の来た点滅を一つ打つ。描くウィンドウと枠を返す。
pub(crate) fn beat(user: &mut User, thread: ThreadId, now: Instant) -> Option<(Hwnd, Option<bool>)> {
    let activation = &user.desktop.activation;
    let foreground = activation.focused() && !activation.other_app_front();
    user.flashes.beat(thread, &user.windows, now, |hwnd| Seen { active: activation.foreground() == Some(hwnd), foreground })
}
