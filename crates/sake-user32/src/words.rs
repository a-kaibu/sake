//! ウィンドウの語の関数の表。関数は [`sake_user32_core::windowwords::calls`] にある。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_user32_core::stray::Strays;
use sake_user32_core::windowwords::calls::{View, get_window_word, set_window_word};

use crate::desktop::DESKTOP;
use crate::frame::FirstUse;
use crate::{Hwnd, User};

pub(super) use sake_user32_core::windowwords::calls::{exchanged, piece_at};

/// 語の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "GetWindowWord", narrow pure(view) get_window_word, FirstUse::UNMEASURED),
    row!(User32, "SetWindowWord", narrow pure(view) set_window_word, FirstUse::UNMEASURED),
];

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let user = ctx.dll_mut();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { windows: &mut user.windows, strays, controls: &user.roles, desktop: Hwnd(DESKTOP), words: &mut user.words }
}
