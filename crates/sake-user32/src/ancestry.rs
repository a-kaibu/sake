//! ウィンドウの木を辿る関数 (user32 の `GetAncestor`・`IsChild`・`GetTopWindow`・`EnumChildWindows`)。
//! 問い合わせの規則と処理は [`sake_user32_core::ancestry`]。
//!
//! EnumChildWindows は呼んだときの子孫を、親が先の深さ優先で Z 順に渡す (Windows 実機 guest/wintree.golden)。次に来るはずの子を
//! 呼び返しが壊せば飛ばす。子が無ければ最後のエラーを変えずに FALSE、終わりまで渡せば最後の呼び返しの答え、0 を返せばそこで止めて FALSE。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_user32_core::ancestry::{self, TopWindows, Tree};
use sake_user32_core::stray::Strays;
use crate::User;
use sake_user32_core::enumwindows::EnumChildWindows;
use super::Hwnd;

/// 木を辿る関数。
pub static APIS: [Api; 4] = [
    row!(User32, "GetAncestor", pure(view) ancestry::get_ancestor, crate::frame::FirstUse::SIZED),
    row!(User32, "IsChild", pure(view) ancestry::is_child),
    row!(User32, "GetTopWindow", pure(view) ancestry::get_top_window),
    row!(User32, "EnumChildWindows", narrow step(crate::enumerate::walking) EnumChildWindows, crate::frame::FirstUse::UNMEASURED),
];

impl TopWindows for User {
    fn front(&self) -> Option<Hwnd> {
        self.listing().first().copied()
    }
}

/// 問い合わせの借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Tree<'a> {
    let (user, _, _, _) = ctx.layers();
    let user: &User = user;
    Tree { windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows }, top: user }
}
