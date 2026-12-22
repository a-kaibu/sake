//! user32 のシステムメニューとクラスのアイコン: GetSystemMenu・DeleteMenu (NScripter のスクリプトの killmenu も)・SetClassLongA・GetClassLongA
//! (Delphi の TApplication.CreateHandle が呼ぶもの)。システムメニューは [`crate::win::user32::menu::Menus`] のメニューなので、
//! GetMenuItemCount・GetMenuItemID はメニューの資源と同じ関数が答える。
//!
//! Windows 実機 (guest/delphiapp.golden、題名の欄・システムメニュー・最小化のボタンのある隠れたポップアップ) で測った規則:
//! - GetSystemMenu(FALSE) は何度呼んでも同じハンドルを返し、項目は SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・
//!   SC_MAXIMIZE・区切り (ID 0)・SC_CLOSE の 7 つ。最後のエラーは変えない。WS_OVERLAPPEDWINDOW の重なるウィンドウも同じ
//!   (guest/sysmenuthick.golden)。GetMenuState は区切りが 0x803、Windows の絵のある SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・
//!   SC_CLOSE が 0x20000000、SC_MOVE・SC_SIZE が 0 (隠れた、最大化していないウィンドウでも SC_RESTORE は灰色にならない)。
//! - DeleteMenu(MF_BYCOMMAND) は ID の項目を消して TRUE、無ければ FALSE。どちらも最後のエラーは変えない。
//! - DeleteMenu(MF_BYPOSITION) (guest/killmenu.golden、NScripter の体験版のメニュー) は位置の項目を消して TRUE。ポップアップの
//!   項目ならサブメニューを入れ子まで壊す。範囲の外と負の位置は FALSE。最後のエラーは変えず、メッセージは送らない。
//!   メニューでないハンドルは ERROR_INVALID_MENU_HANDLE で FALSE。
//! - GetClassLongA(GCL_HICON) はクラスのアイコン。SetClassLongA(GCL_HICON) は前のアイコンを返し、最後のエラーを
//!   ERROR_INVALID_HANDLE にする (成功しても、前のアイコンが無くても)。
//! - GetClassLongA(GCL_STYLE) はクラスの様式。SetClassLongA(GCL_STYLE) は前の様式を返して替え、同じクラスの全てのウィンドウと
//!   GetClassInfoA から見える。どちらも最後のエラーは変えない (guest/classstyle.golden)。
//!
//! 測っていない使い方 (他の様式のウィンドウのシステムメニュー、GetSystemMenu(TRUE)、区切りの ID、MF_BYCOMMAND の無いメニュー、
//! GCL_HICON と GCL_STYLE の他の番号、[`MEASURED_STYLES`] の他の印のある様式、NULL のアイコン、無いウィンドウやメニュー) は `Unsupported`。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::Hwnd;
use crate::win::user32::frame::{WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE, is_captioned_popup};
use crate::win::user32::menu::{Bar, Item, Menu, Menus, Target};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// システムメニューとクラスのアイコンの関数。
pub static APIS: [Api; 5] = [
    api!(User32, "GetSystemMenu", get_system_menu),
    api!(User32, "DeleteMenu", delete_menu),
    api!(User32, "RemoveMenu", remove_menu),
    api!(User32, "SetClassLongA", set_class_long_a),
    api!(User32, "GetClassLongA", get_class_long_a),
];

/// 大きさを変える枠と最大化のボタンのある重なるウィンドウ (WS_OVERLAPPEDWINDOW と、CreateWindowExA が足す WS_CLIPSIBLINGS)。
const OVERLAPPED_WINDOW: u32 = WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPSIBLINGS;

/// 大きさを変える枠の無い、題名の欄とシステムメニューの重なるウィンドウ (Delphi のフォーム) と、最小化のボタン、最小化と最大化のボタンのあるもの。
const FORM_WINDOW: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS;
const FORM_WINDOW_MINIMIZE: u32 = FORM_WINDOW | WS_MINIMIZEBOX;
const FORM_WINDOW_BOXES: u32 = FORM_WINDOW_MINIMIZE | WS_MAXIMIZEBOX;

/// システムメニューを Windows 実機で測った様式か。
///
/// 題名の欄のあるポップアップ (隠れたもの guest/delphiapp.golden、WS_VISIBLE で作った見えるもの guest/sysmenuvis.golden) と、WS_OVERLAPPEDWINDOW の
/// 重なるウィンドウ (guest/sysmenuthick.golden)、題名の欄とシステムメニューの、大きさを変える枠の無い重なるウィンドウ (最小化のボタンか、
/// 最小化と最大化のボタンはあってもなくても。guest/formsys.golden)。WS_CLIPCHILDREN はあってもなくてもよい。どれも項目は同じ 7 つ。
///
/// # 契約
/// - 後: WS_VISIBLE を除いて [`is_captioned_popup`] か、WS_CLIPCHILDREN の他が WS_OVERLAPPEDWINDOW | WS_CLIPSIBLINGS か、WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS と WS_MINIMIZEBOX (と WS_MAXIMIZEBOX) なら真 @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests sysmenuvis::the_default_host_matches_windows) @test(sake::guests formsys::the_default_host_matches_windows) @kani(user_measured_system_menu_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
#[must_use]
pub const fn has_measured_system_menu(style: u32) -> bool {
    is_captioned_popup(style & !WS_VISIBLE) || matches!(style & !WS_CLIPCHILDREN, OVERLAPPED_WINDOW | FORM_WINDOW | FORM_WINDOW_MINIMIZE | FORM_WINDOW_BOXES)
}

/// 実機のシステムメニューの項目の ID (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE)。
pub(in crate::win::user32) const SYSTEM_ITEMS: [u16; 7] = [0xF120, 0xF010, 0xF000, 0xF020, 0xF030, 0, 0xF060];
/// Windows の絵 (HBMMENU_POPUP_*) のついたシステムメニューの項目 (SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE)。
const PICTURED: [u16; 4] = [0xF120, 0xF020, 0xF030, 0xF060];
/// GCL_HICON。
const GCL_HICON: u32 = (-14i32).cast_unsigned();
/// GCL_STYLE。
const GCL_STYLE: u32 = (-26i32).cast_unsigned();
/// 読み書きを測ったクラスの様式の印 (CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS)。
const MEASURED_STYLES: u32 = 0x1 | 0x2 | 0x8;
/// MF_BYCOMMAND。
const MF_BYCOMMAND: u32 = 0;
/// MF_BYPOSITION。
const MF_BYPOSITION: u32 = 0x0400;

/// 番号 `id` のシステムメニューの項目 (0 は区切り)。
///
/// # 契約
/// - 後: 0 は灰色で選べない区切り (GetMenuState 0x803)。SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE は Windows の絵のついた項目 (0x20000000)、他は印の無い項目 (guest/sysmenuthick.golden) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @kani(user_system_menu_items)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> Item)]
pub(in crate::win::user32) fn system_item(id: u16) -> Item {
    let target = if id == 0 { Target::Separator(0) } else { Target::Command(id) };
    Item { checked: false, grayed: id == 0, disabled: id == 0, target, text: Vec::new(), picture: PICTURED.contains(&id), data: 0, radio: false, measured: false }
}

/// # 契約
/// - 拒む: GetSystemMenu(TRUE)、無いウィンドウ、測った様式でないウィンドウは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: ウィンドウのシステムメニュー (最初の呼び出しで実機の 7 つの項目で作り、後は同じハンドル) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きた途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_system_menu(ctx: &mut Ctx<'_, '_, User>, (hwnd, revert): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetSystemMenu";
    if revert != FALSE {
        return Err(unsupported(API, User32Case::RevertSystemMenu));
    }
    let Some(window) = ctx.dll().windows.get(&Hwnd(hwnd)) else {
        return Err(unsupported(API, User32Case::UnmeasuredMissingWindow));
    };
    if !has_measured_system_menu(window.style) {
        return Err(unsupported(API, User32Case::SystemMenuUnmeasuredStyle));
    }
    if let Some(menu) = window.system_menu {
        return Ok(Reply::Return(menu.menu));
    }
    let made = insert_system_menu(&mut ctx.dll_mut().menus).ok_or(End::Limit(kome::Resource::HostMemory))?;
    if let Some(window) = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)) {
        window.system_menu = Some(made);
    }
    Ok(Reply::Return(made.menu))
}

/// システムメニューと、それを位置 0 のポップアップに持つメニュー (アクセラレータの WM_INITMENU が伝える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemMenu {
    /// 7 つの項目のメニュー (GetSystemMenu の答え)。
    pub menu: u32,
    /// `menu` だけを項目に持つメニュー。
    pub bar: u32,
}

/// 実機の 7 つの項目のシステムメニューを作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 新しいシステムメニューと、それを持つメニュー @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 変える: menus
/// - 失敗: 変えうる menus — 項目のメニューを作った後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Menus) -> Option<SystemMenu>)]
fn insert_system_menu(menus: &mut Menus) -> Option<SystemMenu> {
    let items = SYSTEM_ITEMS.iter().map(|&id| system_item(id)).collect();
    let menu = menus.insert(Menu { items, bar: Bar::default() })?;
    let popup = Item { checked: false, grayed: false, disabled: false, target: Target::Popup(menu), text: Vec::new(), picture: false, data: 0, radio: false, measured: false };
    let bar = menus.insert(Menu { items: vec![popup], bar: Bar::default() })?;
    Some(SystemMenu { menu, bar })
}

/// ウィンドウ `hwnd` のシステムメニューを持つメニュー。GetSystemMenu をまだ呼んでいないウィンドウは、どれも同じ初めのシステムメニューを使う
/// (Windows 実機 guest/accelkeys.golden の fresh: 二つ目のウィンドウも同じハンドルで、後の GetSystemMenu は別のメニューを作る)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、GetSystemMenu をまだ呼んでいない、測った様式でないウィンドウは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: GetSystemMenu で作ったものがあればそれ、無ければ初めのシステムメニュー (最初に要るときに作る) @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きた途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd) -> Result<u32, End>)]
pub(in crate::win::user32) fn system_bar(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<u32, End> {
    let window = ctx.dll().windows.get(&hwnd).ok_or(unsupported(api, User32Case::UnmeasuredMissingWindow))?;
    if let Some(made) = window.system_menu {
        return Ok(made.bar);
    }
    if !has_measured_system_menu(window.style) {
        return Err(unsupported(api, User32Case::SystemMenuUnmeasuredStyle));
    }
    if let Some(made) = ctx.dll().menus.first_system {
        return Ok(made.bar);
    }
    let menus = &mut ctx.dll_mut().menus;
    let made = insert_system_menu(menus).ok_or(End::Limit(kome::Resource::HostMemory))?;
    menus.first_system = Some(made);
    Ok(made.bar)
}

/// # 契約
/// - 拒む: MF_BYCOMMAND と MF_BYPOSITION の他の旗、MF_BYCOMMAND の 16 ビットを超える ID・無いメニューは `Unsupported`
/// - 後: 何も送らない。MF_BYCOMMAND は ID の最初の項目 (区切りも。guest/menusep.golden の delete.id0) を消して TRUE、無ければ FALSE。MF_BYPOSITION は範囲の内の位置の項目を消して (ポップアップならサブメニューも入れ子まで壊して) TRUE、範囲の外 (負も) なら FALSE。どちらも最後のエラーは変えない。MF_BYPOSITION のメニューでないハンドルは ERROR_INVALID_MENU_HANDLE で FALSE。最上段の項目を消したら、そのメニューの行を持つウィンドウの並べた長方形を忘れる @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — MF_BYPOSITION のメニューでないハンドルの最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn delete_menu(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DeleteMenu";
    let deleted = match flags {
        MF_BYCOMMAND => {
            let id = u16::try_from(item).map_err(|_| unsupported(API, User32Case::IdOver16Bits))?;
            if ctx.dll().menus.get(menu).is_none() {
                return Err(unsupported(API, User32Case::UnmeasuredMissingMenu));
            }
            ctx.dll_mut().menus.delete_command(menu, id).unwrap_or(false)
        }
        MF_BYPOSITION => {
            if ctx.dll().menus.get(menu).is_none() {
                return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
            }
            let index = usize::try_from(item).unwrap_or(usize::MAX);
            let deleted = ctx.dll_mut().menus.delete_position(menu, index).unwrap_or(false);
            if deleted {
                forget_layout(ctx, menu);
            }
            deleted
        }
        _ => return Err(unsupported(API, User32Case::OtherMenuFlags)),
    };
    Ok(Reply::Return(if deleted { TRUE } else { FALSE }))
}

/// RemoveMenu の旗 `flags` と位置 `item` が、`count` 個の項目のうち外すもの。
///
/// # 契約
/// - 拒む: MF_BYPOSITION の他の旗 (番号で探す形は測っていない) @kani(user_removed_menu_index)
/// - 後: 範囲の内の位置ならその番号、外 (-1 も) なら `None` @kani(user_removed_menu_index) @test(sake::guests formmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, usize) -> Result<Option<usize>, User32Case>)]
pub(super) fn removed_index(flags: u32, item: u32, count: usize) -> Result<Option<usize>, User32Case> {
    if flags != MF_BYPOSITION {
        return Err(User32Case::OtherMenuFlags);
    }
    let index = crate::guest::host_len(item);
    Ok(if index < count { Some(index) } else { None })
}

/// # 契約
/// - 拒む: MF_BYPOSITION の他の旗、kome の失敗なら `End`
/// - 後: 位置の項目を外して TRUE (サブメニューは壊さず、最後のエラーは変えない)。最上段の項目を外したら、そのメニューの行を持つウィンドウの並べた長方形を忘れる (何も送らず、行の高さも次に並べるまで同じ) @test(sake::guests formbar::the_default_host_matches_windows)。範囲の外の位置 (-1 も) は何も変えずに FALSE (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests formmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn remove_menu(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RemoveMenu";
    let count = ctx.dll().menus.get(menu).map_or(0, |menu| menu.items.len());
    let index = removed_index(flags, item, count).map_err(|case| unsupported(API, case))?;
    match ctx.dll_mut().menus.remove_position(menu, index.unwrap_or(usize::MAX)) {
        None => ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE),
        Some(super::Removed::Missing) => Ok(Reply::Return(FALSE)),
        Some(super::Removed::Item(_)) => {
            forget_layout(ctx, menu);
            Ok(Reply::Return(TRUE))
        }
    }
}

/// メニュー `menu` をメニューの行に持つウィンドウの、並べた最上段の項目の長方形を忘れる (次の GetMenuItemRect が WM_UAHINITMENU を送って並べ直す。Windows 実機 guest/killmenu.golden)。
///
/// # 契約
/// - 後: `menu` をメニューの行に持つウィンドウの並べた長方形が空 @test(sake::guests killmenu::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32))]
fn forget_layout(ctx: &mut Ctx<'_, '_, User>, menu: u32) {
    for window in ctx.dll_mut().windows.values_mut() {
        if let Some(placed) = window.menu.as_mut().filter(|placed| placed.handle == menu) {
            placed.items.clear();
        }
    }
}

/// ウィンドウのクラスのアトム。
///
/// # 契約
/// - 拒む: 無いウィンドウは `Unsupported`
/// - 後: ウィンドウのクラスのアトム
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<u16, End>)]
fn class_of(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<u16, End> {
    ctx.dll().windows.get(&Hwnd(hwnd)).map(|window| window.atom).ok_or_else(|| unsupported(api, User32Case::UnmeasuredMissingWindow))
}

/// SetClassLongA・GetClassLongA の扱う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum ClassField {
    /// アイコン。
    Icon,
    /// 様式。
    Style,
}

/// 番号 `index` の指すクラスの欄。
///
/// # 契約
/// - 拒む: GCL_HICON と GCL_STYLE の他の番号 (Windows で測っていない) は `None`
/// - 後: GCL_HICON は `Icon`、GCL_STYLE は `Style` @kani(user_class_fields)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<ClassField>)]
pub(in crate::win::user32) const fn class_field(index: u32) -> Option<ClassField> {
    match index {
        GCL_HICON => Some(ClassField::Icon),
        GCL_STYLE => Some(ClassField::Style),
        _ => None,
    }
}

/// 様式 `style` が、読み書きを測った印だけか。
///
/// # 契約
/// - 後: CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS の他の印が無ければ真 @kani(user_class_fields)
///
/// 篩型で絞らない: 様式はどの値でも (印を見るだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(in crate::win::user32) const fn measured_style(style: u32) -> bool {
    style & !MEASURED_STYLES == 0
}

/// # 契約
/// - 拒む: GCL_HICON と GCL_STYLE の他の番号、NULL のアイコン、測っていない印のある今か新しい様式、無いウィンドウは `Unsupported`
/// - 後: GCL_HICON はクラスのアイコンを替えて前のアイコン (無ければ 0) を返し、最後のエラーを ERROR_INVALID_HANDLE にする @test(the_delphiapp_scenario_translated_matches_windows)。GCL_STYLE はクラスの様式を替えて前の様式を返し、最後のエラーは変えない @test(sake::guests classstyle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — アイコンを替えた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_class_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetClassLongA";
    let field = class_field(index).ok_or(unsupported(API, User32Case::OtherClassIndex))?;
    let atom = class_of(ctx, API, hwnd)?;
    let class = ctx.dll_mut().local.classes.get_mut(&atom).ok_or(unsupported(API, User32Case::WindowWithoutClass))?;
    match field {
        ClassField::Icon => {
            if value == 0 {
                return Err(unsupported(API, User32Case::UnmeasuredNullIcon));
            }
            let old = core::mem::replace(&mut class.icon, value);
            class.icon_replaced = true;
            ctx.fail(WinError::INVALID_HANDLE, old)
        }
        ClassField::Style => {
            if !measured_style(class.style) || !measured_style(value) {
                return Err(unsupported(API, User32Case::UnmeasuredClassStyle));
            }
            Ok(Reply::Return(core::mem::replace(&mut class.style, value)))
        }
    }
}

/// # 契約
/// - 拒む: GCL_HICON と GCL_STYLE の他の番号、測っていない印のある様式、無いウィンドウは `Unsupported`
/// - 後: クラスのアイコンか様式。最後のエラーは変えない @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests classstyle::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_class_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClassLongA";
    let field = class_field(index).ok_or(unsupported(API, User32Case::OtherClassIndex))?;
    let atom = class_of(ctx, API, hwnd)?;
    let class = ctx.dll().local.classes.get(&atom).ok_or(unsupported(API, User32Case::WindowWithoutClass))?;
    match field {
        ClassField::Icon => Ok(Reply::Return(class.icon)),
        ClassField::Style if measured_style(class.style) => Ok(Reply::Return(class.style)),
        ClassField::Style => Err(unsupported(API, User32Case::UnmeasuredClassStyle)),
    }
}
