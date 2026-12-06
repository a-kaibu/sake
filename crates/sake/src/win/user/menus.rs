//! user32 のシステムメニューとクラスのアイコン: GetSystemMenu・DeleteMenu・GetMenuItemCount・GetMenuItemID・
//! SetClassLongA・GetClassLongA (Delphi の TApplication.CreateHandle が呼ぶもの)。
//!
//! Windows 実機 (guest/delphiapp.golden、題名の欄・システムメニュー・最小化のボタンのある隠れたポップアップ) で測った規則:
//! - GetSystemMenu(FALSE) は何度呼んでも同じハンドルを返し、項目は SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・
//!   SC_MAXIMIZE・区切り (ID 0)・SC_CLOSE の 7 つ。最後のエラーは変えない。
//! - DeleteMenu(MF_BYCOMMAND) は ID の項目を消して TRUE、無ければ FALSE。どちらも最後のエラーは変えない。
//! - GetClassLongA(GCL_HICON) はクラスのアイコン。SetClassLongA(GCL_HICON) は前のアイコンを返し、最後のエラーを
//!   ERROR_INVALID_HANDLE にする (成功しても)。
//!
//! 測っていない使い方 (他の様式のウィンドウのシステムメニュー、GetSystemMenu(TRUE)、MF_BYPOSITION、区切りの ID、
//! 範囲の外の位置、GCL_HICON の他の番号、NULL のアイコン、無いウィンドウやメニュー) は `Unsupported`。

use super::Hwnd;
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// システムメニューとクラスのアイコンの関数。
pub static APIS: [Api; 6] = [
    api!("user32", "GetSystemMenu", get_system_menu, 2),
    api!("user32", "DeleteMenu", delete_menu, 3),
    api!("user32", "GetMenuItemCount", get_menu_item_count, 1),
    api!("user32", "GetMenuItemID", get_menu_item_id, 2),
    api!("user32", "SetClassLongA", set_class_long_a, 3),
    api!("user32", "GetClassLongA", get_class_long_a, 2),
];

/// 実機のシステムメニューの項目の ID (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE)。
const SYSTEM_ITEMS: [u32; 7] = [0xF120, 0xF010, 0xF000, 0xF020, 0xF030, 0, 0xF060];
/// GCL_HICON。
const GCL_HICON: u32 = (-14i32).cast_unsigned();
/// MF_BYCOMMAND。
const MF_BYCOMMAND: u32 = 0;

/// # 契約
/// - 前: なし
/// - 拒む: GetSystemMenu(TRUE)、無いウィンドウ、測った様式でないウィンドウは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: ウィンドウのシステムメニュー (最初の呼び出しで実機の 7 つの項目で作り、後は同じハンドル) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: win.user
/// - 失敗: 何も変えない
fn get_system_menu(win: &mut Windows, _: &mut Env<'_>, _: At, [hwnd, revert]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetSystemMenu";
    if revert != FALSE {
        return Err(unsupported(API, "元に戻す GetSystemMenu(TRUE)"));
    }
    let Some(window) = win.user.windows.get(&Hwnd(hwnd)) else {
        return Err(unsupported(API, "実機で測っていない無いウィンドウ"));
    };
    if !super::frame::is_captioned_popup(window.style) {
        return Err(unsupported(API, "測った様式 (題名の欄のあるポップアップ) でないウィンドウのシステムメニュー"));
    }
    if let Some(menu) = window.system_menu {
        return Ok(Reply::Return(menu));
    }
    let menu = win.user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?.0;
    win.user.menus.insert(menu, SYSTEM_ITEMS.to_vec());
    if let Some(window) = win.user.windows.get_mut(&Hwnd(hwnd)) {
        window.system_menu = Some(menu);
    }
    Ok(Reply::Return(menu))
}

/// メニューの項目。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いメニューは `Unsupported`
/// - 後: そのメニューの項目の ID (書き換えられる形で借りる)
/// - 変える: win.user
/// - 失敗: 何も変えない
fn items<'w>(win: &'w mut Windows, api: &'static str, menu: u32) -> Result<&'w mut Vec<u32>, End> {
    win.user.menus.get_mut(&menu).ok_or_else(|| unsupported(api, "実機で測っていない無いメニュー"))
}

/// # 契約
/// - 前: なし
/// - 拒む: MF_BYCOMMAND の他、区切りの ID、無いメニューは `Unsupported`
/// - 後: ID の最初の項目を消して TRUE、無ければ FALSE。最後のエラーは変えない @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
fn delete_menu(win: &mut Windows, _: &mut Env<'_>, _: At, [menu, id, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "DeleteMenu";
    if flags != MF_BYCOMMAND {
        return Err(unsupported(API, "MF_BYCOMMAND の他の旗"));
    }
    if id == 0 {
        return Err(unsupported(API, "区切りの ID"));
    }
    let items = items(win, API, menu)?;
    match items.iter().position(|item| *item == id) {
        Some(at) => {
            items.remove(at);
            Ok(Reply::Return(TRUE))
        }
        None => Ok(Reply::Return(FALSE)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 無いメニューは `Unsupported`
/// - 後: 項目の数。最後のエラーは変えない @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_menu_item_count(win: &mut Windows, _: &mut Env<'_>, _: At, [menu]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetMenuItemCount";
    let count = items(win, API, menu)?.len();
    Ok(Reply::Return(u32::try_from(count).map_err(|_| unsupported(API, "数えきれない項目"))?))
}

/// # 契約
/// - 前: なし
/// - 拒む: 無いメニューと範囲の外の位置は `Unsupported`
/// - 後: 位置の項目の ID (区切りは 0) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_menu_item_id(win: &mut Windows, _: &mut Env<'_>, _: At, [menu, position]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetMenuItemID";
    let items = items(win, API, menu)?;
    let id = usize::try_from(position).ok().and_then(|at| items.get(at)).copied();
    id.map(Reply::Return).ok_or_else(|| unsupported(API, "実機で測っていない範囲の外の位置"))
}

/// ウィンドウのクラスのアトム。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウは `Unsupported`
/// - 後: ウィンドウのクラスのアトム
fn class_of(win: &Windows, api: &'static str, hwnd: u32) -> Result<u16, End> {
    win.user.windows.get(&Hwnd(hwnd)).map(|window| window.atom).ok_or_else(|| unsupported(api, "実機で測っていない無いウィンドウ"))
}

/// # 契約
/// - 前: なし
/// - 拒む: GCL_HICON の他の番号、NULL のアイコン、前のアイコンの無いクラス、無いウィンドウは `Unsupported`
/// - 後: クラスのアイコンを替えて前のアイコンを返し、最後のエラーを ERROR_INVALID_HANDLE にする @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — アイコンを替えた後、最後のエラーを書く途中で止まる
fn set_class_long_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, index, value]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SetClassLongA";
    if index != GCL_HICON {
        return Err(unsupported(API, "GCL_HICON の他の番号"));
    }
    if value == 0 {
        return Err(unsupported(API, "実機で測っていない NULL のアイコン"));
    }
    let atom = class_of(win, API, hwnd)?;
    let class = win.user.classes.get_mut(&atom).ok_or_else(|| unsupported(API, "クラスの無いウィンドウ"))?;
    if class.icon == 0 {
        return Err(unsupported(API, "実機で測っていない、アイコンの無いクラス"));
    }
    let old = core::mem::replace(&mut class.icon, value);
    class.icon_replaced = true;
    win.fail(env, at.thread, WinError::INVALID_HANDLE, old)
}

/// # 契約
/// - 前: なし
/// - 拒む: GCL_HICON の他の番号と無いウィンドウは `Unsupported`
/// - 後: クラスのアイコン。最後のエラーは変えない @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_class_long_a(win: &mut Windows, _: &mut Env<'_>, _: At, [hwnd, index]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetClassLongA";
    if index != GCL_HICON {
        return Err(unsupported(API, "GCL_HICON の他の番号"));
    }
    let atom = class_of(win, API, hwnd)?;
    let icon = win.user.classes.get(&atom).map(|class| class.icon).ok_or_else(|| unsupported(API, "クラスの無いウィンドウ"))?;
    Ok(Reply::Return(icon))
}
