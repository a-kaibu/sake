//! user32 のシステムメニューとクラスのアイコン: GetSystemMenu・DeleteMenu (NScripter のスクリプトの killmenu も)・SetClassLongA・GetClassLongA
//! (Delphi の TApplication.CreateHandle が呼ぶもの)。システムメニューは [`crate::win::user32::menu::Menus`] のメニューなので、
//! GetMenuItemCount・GetMenuItemID はメニューの資源と同じ関数が答える。
//!
//! Windows 実機 (guest/delphiapp.golden、題名の欄・システムメニュー・最小化のボタンのある隠れたポップアップ) で測った規則:
//! - GetSystemMenu(FALSE) は何度呼んでも同じハンドルを返し、項目は SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・
//!   SC_MAXIMIZE・区切り (ID 0)・SC_CLOSE の 7 つ。最後のエラーは変えない。
//! - DeleteMenu(MF_BYCOMMAND) は ID の項目を消して TRUE、無ければ FALSE。どちらも最後のエラーは変えない。
//! - DeleteMenu(MF_BYPOSITION) (guest/killmenu.golden、NScripter の体験版のメニュー) は位置の項目を消して TRUE。ポップアップの
//!   項目ならサブメニューを入れ子まで壊す。範囲の外と負の位置は FALSE。最後のエラーは変えず、メッセージは送らない。
//!   メニューでないハンドルは ERROR_INVALID_MENU_HANDLE で FALSE。
//! - GetClassLongA(GCL_HICON) はクラスのアイコン。SetClassLongA(GCL_HICON) は前のアイコンを返し、最後のエラーを
//!   ERROR_INVALID_HANDLE にする (成功しても、前のアイコンが無くても)。
//!
//! 測っていない使い方 (他の様式のウィンドウのシステムメニュー、GetSystemMenu(TRUE)、区切りの ID、MF_BYCOMMAND の無いメニュー、
//! GCL_HICON の他の番号、NULL のアイコン、無いウィンドウやメニュー) は `Unsupported`。

use crate::win::user32::Hwnd;
use crate::win::user32::menu::{Bar, Item, Menu, Target};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// システムメニューとクラスのアイコンの関数。
pub static APIS: [Api; 4] = [
    api!("user32", "GetSystemMenu", get_system_menu),
    api!("user32", "DeleteMenu", delete_menu),
    api!("user32", "SetClassLongA", set_class_long_a),
    api!("user32", "GetClassLongA", get_class_long_a),
];

/// 実機のシステムメニューの項目の ID (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE)。
pub(in crate::win::user32) const SYSTEM_ITEMS: [u16; 7] = [0xF120, 0xF010, 0xF000, 0xF020, 0xF030, 0, 0xF060];
/// GCL_HICON。
const GCL_HICON: u32 = (-14i32).cast_unsigned();
/// MF_BYCOMMAND。
const MF_BYCOMMAND: u32 = 0;
/// MF_BYPOSITION。
const MF_BYPOSITION: u32 = 0x0400;

/// # 契約
/// - 前: なし
/// - 拒む: GetSystemMenu(TRUE)、無いウィンドウ、測った様式でないウィンドウは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: ウィンドウのシステムメニュー (最初の呼び出しで実機の 7 つの項目で作り、後は同じハンドル) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: win.user32
/// - 失敗: 何も変えない
fn get_system_menu(win: &mut Windows, _: &mut Env<'_>, _: At, [hwnd, revert]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetSystemMenu";
    if revert != FALSE {
        return Err(unsupported(API, "元に戻す GetSystemMenu(TRUE)"));
    }
    let Some(window) = win.user32.windows.get(&Hwnd(hwnd)) else {
        return Err(unsupported(API, "実機で測っていない無いウィンドウ"));
    };
    if !crate::win::user32::frame::is_captioned_popup(window.style) {
        return Err(unsupported(API, "測った様式 (題名の欄のあるポップアップ) でないウィンドウのシステムメニュー"));
    }
    if let Some(menu) = window.system_menu {
        return Ok(Reply::Return(menu));
    }
    let items = SYSTEM_ITEMS.iter().map(|&id| Item { checked: false, grayed: false, target: Target::Command(id), text: Vec::new(), measured: false }).collect();
    let menu = win.user32.menus.insert(Menu { items, bar: Bar::default() }).ok_or(End::Limit(kome::Resource::HostMemory))?;
    if let Some(window) = win.user32.windows.get_mut(&Hwnd(hwnd)) {
        window.system_menu = Some(menu);
    }
    Ok(Reply::Return(menu))
}

/// # 契約
/// - 前: なし
/// - 拒む: MF_BYCOMMAND と MF_BYPOSITION の他の旗、MF_BYCOMMAND の区切りの ID・16 ビットを超える ID・無いメニューは `Unsupported`
/// - 後: 何も送らない。MF_BYCOMMAND は ID の最初の項目を消して TRUE、無ければ FALSE。MF_BYPOSITION は範囲の内の位置の項目を消して (ポップアップならサブメニューも入れ子まで壊して) TRUE、範囲の外 (負も) なら FALSE。どちらも最後のエラーは変えない。MF_BYPOSITION のメニューでないハンドルは ERROR_INVALID_MENU_HANDLE で FALSE。最上段の項目を消したら、そのメニューの行を持つウィンドウの並べた長方形を忘れる @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::killmenu killmenu::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — MF_BYPOSITION のメニューでないハンドルの最後のエラーを書く途中で止まる。メニューは変えない
fn delete_menu(win: &mut Windows, env: &mut Env<'_>, at: At, [menu, item, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "DeleteMenu";
    let deleted = match flags {
        MF_BYCOMMAND => {
            if item == 0 {
                return Err(unsupported(API, "区切りの ID"));
            }
            let id = u16::try_from(item).map_err(|_| unsupported(API, "16 ビットを超える ID"))?;
            if win.user32.menus.get(menu).is_none() {
                return Err(unsupported(API, "実機で測っていない無いメニュー"));
            }
            win.user32.menus.delete_command(menu, id).unwrap_or(false)
        }
        MF_BYPOSITION => {
            if win.user32.menus.get(menu).is_none() {
                return win.fail(env, at.thread, WinError::INVALID_MENU_HANDLE, FALSE);
            }
            let index = usize::try_from(item).unwrap_or(usize::MAX);
            let deleted = win.user32.menus.delete_position(menu, index).unwrap_or(false);
            if deleted {
                forget_layout(win, menu);
            }
            deleted
        }
        _ => return Err(unsupported(API, "MF_BYCOMMAND と MF_BYPOSITION の他の旗")),
    };
    Ok(Reply::Return(if deleted { TRUE } else { FALSE }))
}

/// メニュー `menu` をメニューの行に持つウィンドウの、並べた最上段の項目の長方形を忘れる (次に並べるまで GetMenuItemRect は答えない)。
///
/// # 契約
/// - 前: なし
/// - 後: `menu` をメニューの行に持つウィンドウの並べた長方形が空 @test(sake::killmenu killmenu::the_default_host_matches_windows)
/// - 変える: win.user32
fn forget_layout(win: &mut Windows, menu: u32) {
    for window in win.user32.windows.values_mut() {
        if let Some(placed) = window.menu.as_mut().filter(|placed| placed.handle == menu) {
            placed.items.clear();
        }
    }
}

/// ウィンドウのクラスのアトム。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウは `Unsupported`
/// - 後: ウィンドウのクラスのアトム
fn class_of(win: &Windows, api: &'static str, hwnd: u32) -> Result<u16, End> {
    win.user32.windows.get(&Hwnd(hwnd)).map(|window| window.atom).ok_or_else(|| unsupported(api, "実機で測っていない無いウィンドウ"))
}

/// # 契約
/// - 前: なし
/// - 拒む: GCL_HICON の他の番号、NULL のアイコン、無いウィンドウは `Unsupported`
/// - 後: クラスのアイコンを替えて前のアイコン (無ければ 0) を返し、最後のエラーを ERROR_INVALID_HANDLE にする @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: env, win.user32
/// - 失敗: 変えうる env, win.user32 — アイコンを替えた後、最後のエラーを書く途中で止まる
fn set_class_long_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, index, value]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SetClassLongA";
    if index != GCL_HICON {
        return Err(unsupported(API, "GCL_HICON の他の番号"));
    }
    if value == 0 {
        return Err(unsupported(API, "実機で測っていない NULL のアイコン"));
    }
    let atom = class_of(win, API, hwnd)?;
    let class = win.user32.classes.get_mut(&atom).ok_or_else(|| unsupported(API, "クラスの無いウィンドウ"))?;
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
    let icon = win.user32.classes.get(&atom).map(|class| class.icon).ok_or_else(|| unsupported(API, "クラスの無いウィンドウ"))?;
    Ok(Reply::Return(icon))
}
