//! タッチの入力を受けるウィンドウ (user32 の RegisterTouchWindow・UnregisterTouchWindow・IsTouchWindow)。
//!
//! Windows 実機 (808、guest/rawinput.golden の touch.*) で測った: 旗はウィンドウに残り、登録し直すと置き換わる。登録していない
//! ウィンドウの IsTouchWindow は FALSE で旗に触れず、UnregisterTouchWindow は TRUE。知らない旗は ERROR_INVALID_FLAGS、無い
//! ウィンドウは ERROR_INVALID_WINDOW_HANDLE。成功は最後のエラーを変えない。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest as Caller;
use sake_user32_core::stray::Strays;
use sake_user32_core::touch::{self, View};
use crate::User;

pub mod gesture;

/// 関数の表。
pub static APIS: [Api; 3] = [
    row!(User32, "RegisterTouchWindow", narrow pure(view) touch::register_touch_window, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "UnregisterTouchWindow", narrow pure(view) touch::unregister_touch_window, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "IsTouchWindow", narrow pure(view) touch::is_touch_window, crate::frame::FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { windows: &user.windows, strays, touches: &mut user.digitizer.touches, guest: Caller::new(env, process) }
}
