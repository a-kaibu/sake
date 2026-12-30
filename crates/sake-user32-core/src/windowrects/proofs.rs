use sake_winapi::args::Hwnd;

use super::menu_field;
use crate::window::Family;

/// GetMenu: 任意の子の番号と付けたメニューで、子のウィンドウは子の番号、上のウィンドウは付けたメニュー (無ければ 0) であること。
#[kani::proof]
#[kani::unwind(1)]
fn user_get_menu_field() {
    let id: u32 = kani::any();
    let menu: Option<u32> = if kani::any() { Some(kani::any()) } else { None };
    let child = Family::Child { parent: Hwnd(kani::any()), id };
    assert_eq!(menu_field(child, menu), id);
    assert_eq!(menu_field(Family::Top, menu), menu.unwrap_or(0));
    let owned = Family::Owned { owner: Hwnd(kani::any()) };
    assert_eq!(menu_field(owned, menu), menu.unwrap_or(0));
}
