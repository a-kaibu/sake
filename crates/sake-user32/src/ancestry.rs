//! ウィンドウの木を辿る関数 (user32 の `GetAncestor`・`IsChild`・`GetTopWindow`・`EnumChildWindows`)。
//! 問い合わせの規則と処理は [`sake_user32_core::ancestry`]。
//!
//! EnumChildWindows は呼んだときの子孫を、親が先の深さ優先で Z 順に渡す (Windows 実機 guest/wintree.golden)。次に来るはずの子を
//! 呼び返しが壊せば飛ばす。子が無ければ最後のエラーを変えずに FALSE、終わりまで渡せば最後の呼び返しの答え、0 を返せばそこで止めて FALSE。

#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE};
use sake::win::args::Param;
use sake::win::ctx::Ctx;
use sake_user32_core::ancestry::{self, TopWindows, Tree};
use sake_user32_core::stray::Strays;
use crate::User;
use sake::win::Reply;

use super::enumerate::Reach;
use super::{Hwnd, desktop};

/// 木を辿る関数。
pub static APIS: [Api; 4] = [
    row!(User32, "GetAncestor", pure(view) ancestry::get_ancestor, crate::frame::FirstUse::SIZED),
    row!(User32, "IsChild", pure(view) ancestry::is_child),
    row!(User32, "GetTopWindow", pure(view) ancestry::get_top_window),
    row!(User32, "EnumChildWindows", enum_child_windows),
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

/// EnumChildWindows の親 `parent` が最上位のウィンドウの列挙になるなら、その範囲。
///
/// # 契約
/// - 拒む: NULL とデスクトップの他 (そのウィンドウの子孫の列挙) は `None`
/// - 後: NULL は最上位のウィンドウだけ、デスクトップはその子孫も @kani(user_child_enum_reach)
const fn top_reach(parent: u32) -> Option<Reach> {
    match parent {
        0 => Some(Reach::Tops),
        desktop::DESKTOP => Some(Reach::Descendants),
        _ => None,
    }
}

/// # 契約
/// - 拒む: NULL とデスクトップは [`super::enumerate::every`] の拒むもの
/// - 後: 子孫を親が先の深さ優先で呼び返しへ渡す列挙を始める。子が無ければ FALSE、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。NULL は最上位のウィンドウだけ、デスクトップは最上位のウィンドウとその子孫 @test(sake::guests wintree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, Param)) -> Result<Reply, End>)]
fn enum_child_windows(ctx: &mut Ctx<'_, '_, User>, (parent, proc_addr, data): (Hwnd, Va, Param)) -> Result<Reply, End> {
    if let Some(reach) = top_reach(parent.0) {
        return super::enumerate::every(ctx, "EnumChildWindows", (proc_addr, data), reach);
    }
    if let Err(reply) = super::api::window_or_fail(ctx, parent.0, FALSE)? {
        return Ok(reply);
    }
    let mut rest = ctx.dll().windows.descendants(parent);
    rest.reverse();
    super::enumerate::begin(ctx, (proc_addr, data), (rest, None), FALSE)
}
