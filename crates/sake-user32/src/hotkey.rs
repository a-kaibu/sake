//! RegisterHotKey・UnregisterHotKey の表と、押したキーの WM_HOTKEY。決まりと登録の関数は
//! [`sake_user32_core::hotkey`] にある。

use sake::end::End;
use sake::win::Env;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_user32_core::hotkey::calls::{View, register_hot_key, unregister_hot_key};
use sake_user32_core::hotkey::{Chord, Pressed};

use crate::frame::FirstUse;
use crate::{Message, TickCount, User};

pub use sake_user32_core::hotkey::calls::Target;

/// WM_HOTKEY。
pub(crate) use sake_user32_core::wm::WM_HOTKEY;

/// ホットキーの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "RegisterHotKey", narrow pure(view) register_hot_key, FirstUse::UNMEASURED),
    row!(User32, "UnregisterHotKey", narrow pure(view) unregister_hot_key, FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let thread = ctx.thread();
    let (user, _, _, _) = ctx.layers();
    View { windows: &user.windows, thread, hot_keys: &mut user.desktop.hot_keys }
}

/// 押したキーと修飾の組 `chord` がホットキーなら WM_HOTKEY を投函して真 (キーはウィンドウへ送らない)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 上の通り。押し続けで MOD_NOREPEAT なら何も投函せずに真 @test(sake::guests smallwin::the_default_host_matches_windows)
pub(crate) fn pressed(user: &mut User, env: &mut Env<'_>, chord: Chord, repeated: bool) -> Result<bool, End> {
    let strike = match user.desktop.hot_keys.press(chord, repeated) {
        Pressed::Passed => return Ok(false),
        Pressed::Held => return Ok(true),
        Pressed::Struck(strike) => strike,
    };
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    let hwnd = match strike.target.window {
        Some(window) => window.0,
        None => 0,
    };
    let message = Message { hwnd, message: WM_HOTKEY, wparam: u64::from(strike.id), lparam: sake_user32_core::message::signed(strike.lparam), time, pt };
    crate::msg::post(user, env, strike.target.thread, message)?;
    Ok(true)
}
