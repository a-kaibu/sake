//! user32 のシステムメニュー: GetSystemMenu・DeleteMenu (NScripter のスクリプトの killmenu も)。システムメニューは [`crate::menu::Menus`] のメニューなので、
//! GetMenuItemCount・GetMenuItemID はメニューの資源と同じ関数が答える。
//!
//! Windows 実機 (guest/delphiapp.golden、題名の欄・システムメニュー・最小化のボタンのある隠れたポップアップ) で測った規則:
//! - GetSystemMenu(FALSE) は何度呼んでも同じハンドルを返し、項目は SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・
//!   SC_MAXIMIZE・区切り (ID 0)・SC_CLOSE の 7 つ。最後のエラーは変えない。題名の欄と WS_SYSMENU のある重なるウィンドウも、枠とボタンに
//!   よらず同じで、WS_SYSMENU の無いウィンドウは NULL (guest/sysmenuthick.golden・sysmenusingle.golden)。GetMenuState は区切りが 0x803、Windows の絵のある SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・
//!   SC_CLOSE が 0x20000000、SC_MOVE・SC_SIZE が 0 (隠れた、最大化していないウィンドウでも SC_RESTORE は灰色にならない)。
//! - DeleteMenu(MF_BYCOMMAND) は ID の項目を消して TRUE、無ければ FALSE。どちらも最後のエラーは変えない。
//! - DeleteMenu(MF_BYPOSITION) (guest/killmenu.golden、NScripter の体験版のメニュー) は位置の項目を消して TRUE。ポップアップの
//!   項目ならサブメニューを入れ子まで壊す。範囲の外と負の位置は FALSE。最後のエラーは変えず、メッセージは送らない。
//!   メニューでないハンドルは ERROR_INVALID_MENU_HANDLE で FALSE。
//!
//! 測っていない使い方 (他の様式のウィンドウのシステムメニュー、GetSystemMenu(TRUE)、区切りの ID、MF_BYCOMMAND の無いメニュー、無いメニュー) は `Unsupported`。

use crate::cases::User32Case;
use crate::User;
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::menu::system::calls::{self, SystemMenu, system_menu};

use super::asked;

pub static APIS: [Api; 3] = [
    row!(User32, "GetSystemMenu", narrow pure(asked::asking) calls::get_system_menu, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "DeleteMenu", pure(asked::removing) calls::delete_menu),
    row!(User32, "RemoveMenu", pure(asked::removing) calls::remove_menu, crate::frame::FirstUse::SIZED),
];

/// ウィンドウ `hwnd` のシステムメニューを持つメニュー。GetSystemMenu をまだ呼んでいないウィンドウは、どれも同じ初めのシステムメニューを使う
/// (Windows 実機 guest/accelkeys.golden の fresh: 二つ目のウィンドウも同じハンドルで、後の GetSystemMenu は別のメニューを作る)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、GetSystemMenu をまだ呼んでいない、測った様式でないウィンドウは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: GetSystemMenu で作ったものがあればそれ、無ければ初めのシステムメニュー (最初に要るときに作る) @test(sake::guests accelkeys::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd) -> Result<u32, End>)]
pub(crate) fn system_bar(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<u32, End> {
    let window = ctx.dll().windows.get(&hwnd).ok_or(unsupported(api, User32Case::UnmeasuredMissingWindow))?;
    if let Some(made) = ctx.dll().menus.system_of(hwnd) {
        return Ok(made.bar.get());
    }
    if system_menu(window.style) != Some(SystemMenu::Standard) {
        return Err(unsupported(api, User32Case::SystemMenuUnmeasuredStyle));
    }
    let made = ctx.dll_mut().menus.shared_system().ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(made.bar.get())
}
