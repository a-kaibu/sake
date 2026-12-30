//! 項目を足し替えて読む関数と、メニュー全体の欄の関数の表と借りる状態。処理は [`sake_user32_core::menu::calls`]。MENUITEMINFO と MENUINFO の関数は、番地の欄のある構造体なので
//! 32 ビットのプログラムだけに出す。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::menu::calls::{Editing, flagged, items, names, whole};

use crate::User;
use crate::frame::FirstUse;

/// 項目とメニューの欄の関数。
pub static APIS: [Api; 16] = [
    row!(User32, "AppendMenuA", pure(view) flagged::append_menu_a, FirstUse::CALLED),
    row!(User32, "AppendMenuW", pure(view) flagged::append_menu_w, FirstUse::CALLED),
    row!(User32, "InsertMenuA", pure(view) flagged::insert_menu_a, FirstUse::CALLED),
    row!(User32, "InsertMenuW", pure(view) flagged::insert_menu_w, FirstUse::CALLED),
    row!(User32, "ModifyMenuA", pure(view) flagged::modify_menu_a, FirstUse::CALLED),
    row!(User32, "ModifyMenuW", pure(view) flagged::modify_menu_w, FirstUse::CALLED),
    row!(User32, "InsertMenuItemA", narrow pure(view) items::insert_menu_item_a, FirstUse::CALLED),
    row!(User32, "InsertMenuItemW", narrow pure(view) items::insert_menu_item_w, FirstUse::CALLED),
    row!(User32, "SetMenuItemInfoA", narrow pure(view) items::set_menu_item_info_a, FirstUse::CALLED),
    row!(User32, "SetMenuItemInfoW", narrow pure(view) items::set_menu_item_info_w, FirstUse::CALLED),
    row!(User32, "GetMenuItemInfoA", narrow pure(view) items::get_menu_item_info_a, FirstUse::CALLED),
    row!(User32, "GetMenuItemInfoW", narrow pure(view) items::get_menu_item_info_w, FirstUse::CALLED),
    row!(User32, "GetMenuStringA", narrow pure(view) names::get_menu_string_a, FirstUse::CALLED),
    row!(User32, "GetMenuStringW", pure(view) names::get_menu_string_w, FirstUse::CALLED),
    row!(User32, "GetMenuInfo", narrow pure(view) whole::get_menu_info, FirstUse::UNMEASURED),
    row!(User32, "SetMenuInfo", narrow pure(view) whole::set_menu_info, FirstUse::UNMEASURED),
];

/// 関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Editing<'a> {
    let (process, code_page) = (ctx.process(), ctx.core().code_page);
    let (user, _, _, env) = ctx.layers();
    Editing { menus: &mut user.menus, bars: &user.bars, guest: Guest::new(env, process), code_page }
}
