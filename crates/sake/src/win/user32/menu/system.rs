//! user32 のシステムメニューとクラスのアイコン: GetSystemMenu・DeleteMenu (NScripter のスクリプトの killmenu も)・SetClassLongA・GetClassLongA
//! (Delphi の TApplication.CreateHandle が呼ぶもの)。システムメニューは [`crate::win::user32::menu::Menus`] のメニューなので、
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
//! - GetClassLongA(GCL_HICON) はクラスのアイコン。SetClassLongA(GCL_HICON) は前のアイコンを返し、最後のエラーを
//!   ERROR_INVALID_HANDLE にする (成功しても、前のアイコンが無くても)。
//! - GetClassLongA(GCL_STYLE) はクラスの様式。SetClassLongA(GCL_STYLE) は前の様式を返して替え、同じクラスの全てのウィンドウと
//!   GetClassInfoA から見える。どちらも最後のエラーは変えない (guest/classstyle.golden)。
//!
//! 測っていない使い方 (他の様式のウィンドウのシステムメニュー、GetSystemMenu(TRUE)、区切りの ID、MF_BYCOMMAND の無いメニュー、
//! GCL_HICON・GCL_STYLE・GCW_ATOM の他の番号、[`MEASURED_STYLES`] の他の印のある様式、NULL のアイコン、SetClassLongA の無いウィンドウ、無いメニュー) は `Unsupported`。

use std::num::NonZeroU32;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::Hwnd;
use crate::win::user32::frame::{WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE, is_captioned_popup};
use crate::win::user32::menu::state::{HIGH_FLAGS, MF_BYPOSITION, find};
use crate::win::user32::menu::item::{Fields, Item, Kind};
use crate::win::user32::menu::{Menu, Menus};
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

/// ウィンドウのシステムメニュー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemMenu {
    /// 無い (GetSystemMenu は NULL)。
    Absent,
    /// 7 つの項目 (様式のボタンや枠で変わらない)。
    Standard,
}

/// 様式 `style` のウィンドウのシステムメニュー (Windows 実機 guest/sysmenustyle.golden、WS_VISIBLE で作った見えるポップアップは
/// guest/sysmenuvis.golden。WS_OVERLAPPEDWINDOW は guest/sysmenuthick.golden、Delphi のフォームは guest/formsys.golden)。
///
/// # 契約
/// - 拒む: 題名の欄のある隠れた重なるウィンドウかポップアップでも、WS_VISIBLE を除いて [`is_captioned_popup`] でもなければ `None` (Windows で測っていない)
/// - 後: WS_SYSMENU があれば `Standard`、無ければ `Absent` @test(sake::guests sysmenustyle::the_default_host_matches_windows) @test(sake::guests sysmenuvis::the_default_host_matches_windows) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests formsys::the_default_host_matches_windows) @kani(user_measured_system_menu_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<SystemMenu>)]
#[must_use]
pub const fn system_menu(style: u32) -> Option<SystemMenu> {
    const BOXES: u32 = WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
    let hidden = style & WS_CAPTION == WS_CAPTION && style & !(WS_CAPTION | BOXES | WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) == 0;
    if !hidden && !is_captioned_popup(style & !WS_VISIBLE) {
        return None;
    }
    Some(if style & WS_SYSMENU == 0 { SystemMenu::Absent } else { SystemMenu::Standard })
}

/// 実機のシステムメニューの項目の ID (SC_RESTORE・SC_MOVE・SC_SIZE・SC_MINIMIZE・SC_MAXIMIZE・区切り・SC_CLOSE)。
pub(in crate::win::user32) const SYSTEM_ITEMS: [u32; 7] = [0xF120, 0xF010, 0xF000, 0xF020, 0xF030, 0, 0xF060];
/// Windows の絵 (HBMMENU_POPUP_*) のついたシステムメニューの項目 (SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE)。
const PICTURED: [u32; 4] = [0xF120, 0xF020, 0xF030, 0xF060];
/// GCL_HICON。
const GCL_HICON: u32 = (-14i32).cast_unsigned();
/// GCL_STYLE。
const GCL_STYLE: u32 = (-26i32).cast_unsigned();
/// GCW_ATOM。
const GCW_ATOM: u32 = (-32i32).cast_unsigned();
/// 読み書きを測ったクラスの様式の印 (CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS)。
const MEASURED_STYLES: u32 = 0x1 | 0x2 | 0x8;
/// 番号 `id` のシステムメニューの項目 (0 は区切り)。
///
/// # 契約
/// - 後: 0 は灰色で選べない区切り (GetMenuState 0x803)。SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE は Windows の絵のついた項目 (0x20000000)、他は印の無い項目 (guest/sysmenuthick.golden) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @kani(user_system_menu_items)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Item)]
pub(in crate::win::user32) fn system_item(id: u32) -> Item {
    if id == 0 {
        return Item::new(Fields { kind: Some(Kind::SEPARATOR), ..Fields::default() });
    }
    Item { id, picture: PICTURED.contains(&id), ..Item::default() }
}

/// # 契約
/// - 拒む: GetSystemMenu(TRUE)、NULL でない無いウィンドウ、測った様式でないウィンドウは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: ウィンドウのシステムメニュー (最初の呼び出しで実機の 7 つの項目で作り、後は同じハンドル)。WS_SYSMENU の無いウィンドウは NULL で、最後のエラーは変えない。NULL は ERROR_INVALID_WINDOW_HANDLE で NULL @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests sysmenusingle::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中か、ハンドルが尽きた途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_system_menu(ctx: &mut Ctx<'_, '_, User>, (hwnd, revert): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetSystemMenu";
    if revert != FALSE {
        return Err(unsupported(API, User32Case::RevertSystemMenu));
    }
    if hwnd == 0 {
        return super::super::imewnd::missing(ctx, hwnd, 0);
    }
    let Some(window) = ctx.dll().windows.get(&Hwnd(hwnd)) else {
        return Err(unsupported(API, User32Case::UnmeasuredMissingWindow));
    };
    match system_menu(window.style).ok_or(unsupported(API, User32Case::SystemMenuUnmeasuredStyle))? {
        SystemMenu::Absent => return Ok(Reply::Return(0)),
        SystemMenu::Standard => {}
    }
    if let Some(menu) = window.system_menu {
        return Ok(Reply::Return(menu.get()));
    }
    let made = insert_system_menu(&mut ctx.dll_mut().menus).ok_or(End::Limit(kome::Resource::HostMemory))?;
    if let Some(window) = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)) {
        window.system_menu = Some(made.menu);
    }
    Ok(Reply::Return(made.menu.get()))
}

/// システムメニューと、それを位置 0 のポップアップに持つメニュー (アクセラレータの WM_INITMENU が伝える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeSystemMenu {
    /// 7 つの項目のメニュー (GetSystemMenu の答え)。
    pub menu: NonZeroU32,
    /// `menu` だけを項目に持つメニュー。
    pub bar: NonZeroU32,
}

impl Menus {
    /// GetSystemMenu で作った `menu` を持つメニュー。
    ///
    /// # 契約
    /// - 拒む: GetSystemMenu で作ったメニューでなければ `None`
    /// - 後: それを位置 0 に持つメニュー @test(sake::guests accelkeys::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, NonZeroU32) -> Option<NonZeroU32>)]
    fn system_bar_of(&self, menu: NonZeroU32) -> Option<NonZeroU32> {
        self.systems.iter().find(|made| made.menu == menu).map(|made| made.bar)
    }

    /// ウィンドウを壊すときに、GetSystemMenu で作った `menu` を、それを持つメニューと共に壊す。
    ///
    /// # 契約
    /// - 後: GetSystemMenu で作った `menu` とそれを持つメニューが無い。作ったものでなければ何も変えない @test(a_window_takes_its_system_menu_with_it)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, NonZeroU32))]
    pub(in crate::win::user32) fn destroy_system(&mut self, menu: NonZeroU32) {
        if let Some(bar) = self.system_bar_of(menu) {
            self.systems.retain(|made| made.menu != menu);
            self.destroy(bar.get());
        }
    }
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
#[flux_rs::spec(fn(&mut Menus) -> Option<MadeSystemMenu>)]
pub(super) fn insert_system_menu(menus: &mut Menus) -> Option<MadeSystemMenu> {
    let items = SYSTEM_ITEMS.iter().map(|&id| system_item(id)).collect();
    let menu = menus.insert(Menu { items, ..Menu::default() })?;
    let popup = Item { id: menu.get(), sub: Some(menu.get()), ..Item::default() };
    let bar = menus.insert(Menu { items: vec![popup], ..Menu::default() })?;
    let made = MadeSystemMenu { menu, bar };
    menus.systems.push(made);
    Some(made)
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
    if let Some(bar) = window.system_menu.and_then(|menu| ctx.dll().menus.system_bar_of(menu)) {
        return Ok(bar.get());
    }
    if system_menu(window.style) != Some(SystemMenu::Standard) {
        return Err(unsupported(api, User32Case::SystemMenuUnmeasuredStyle));
    }
    if let Some(made) = ctx.dll().menus.first_system {
        return Ok(made.bar.get());
    }
    let menus = &mut ctx.dll_mut().menus;
    let made = insert_system_menu(menus).ok_or(End::Limit(kome::Resource::HostMemory))?;
    menus.first_system = Some(made);
    Ok(made.bar.get())
}

/// 項目を外す関数のサブメニューの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Submenu {
    /// 入れ子まで壊す (DeleteMenu)。
    Destroyed,
    /// 生かしておく (RemoveMenu)。
    Kept,
}

/// 外す項目を位置で探すか (他は番号で探す)。
///
/// # 契約
/// - 拒む: 上位の 16 ビットの旗があれば `None`
/// - 後: MF_BYPOSITION があれば真 (他の旗は見ない) @kani(user_removed_menu_index) @test(sake::guests menuodd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
const fn placed(flags: u32) -> Option<bool> {
    if flags & HIGH_FLAGS != 0 { None } else { Some(flags & MF_BYPOSITION != 0) }
}

/// 番号か位置の項目を外す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 上位の 16 ビットの旗があれば、メニューを確かめる前に ERROR_INVALID_FLAGS で FALSE。他は (MF_BYPOSITION の他の旗は見ない) 番号 (サブメニューの中も探す) か位置の項目を外して TRUE (最後のエラーは変えず、何も送らない)。サブメニューは `submenu` のとおり。最上段の項目を外したら、そのメニューの行を持つウィンドウの並べた長方形を忘れる (行の高さは次に並べるまで同じ)。無い番号と範囲の外 (負も) の位置は FALSE (最後のエラーは変えない)、メニューでないハンドルは ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuodd::the_default_host_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows) @test(sake::guests formbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32, u32), Submenu) -> Result<Reply, End>)]
fn take_out(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (menu, item, flags): (u32, u32, u32), submenu: Submenu) -> Result<Reply, End> {
    let Some(by_position) = placed(flags) else {
        return ctx.fail(WinError::INVALID_FLAGS, FALSE);
    };
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let Some((owner, index)) = find(&ctx.dll().menus, menu, item, by_position) else {
        return Ok(Reply::Return(FALSE));
    };
    let menus = &mut ctx.dll_mut().menus;
    let sub = menus.remove_item(owner, index).ok_or(unsupported(api, User32Case::DestroyedMenu))?.sub;
    if let (Some(sub), Submenu::Destroyed) = (sub, submenu) {
        menus.destroy(sub);
    }
    forget_layout(ctx, owner);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`take_out`] の拒むもの
/// - 後: サブメニューも (入れ子まで) 壊す [`take_out`] @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`take_out`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn delete_menu(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    take_out(ctx, "DeleteMenu", args, Submenu::Destroyed)
}

/// # 契約
/// - 拒む: [`take_out`] の拒むもの
/// - 後: サブメニューを壊さない [`take_out`] @test(sake::guests formmenu::the_default_host_matches_windows) @test(sake::guests menuodd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`take_out`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn remove_menu(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    take_out(ctx, "RemoveMenu", args, Submenu::Kept)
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
            placed.items = Box::default();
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
    /// アトム (GCW_ATOM)。
    Atom,
}

/// 番号 `index` の指すクラスの欄。
///
/// # 契約
/// - 拒む: GCL_HICON・GCL_STYLE・GCW_ATOM の他の番号 (Windows で測っていない) は `None`
/// - 後: GCL_HICON は `Icon`、GCL_STYLE は `Style`、GCW_ATOM は `Atom` @kani(user_class_fields)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<ClassField>)]
pub(in crate::win::user32) const fn class_field(index: u32) -> Option<ClassField> {
    match index {
        GCL_HICON => Some(ClassField::Icon),
        GCL_STYLE => Some(ClassField::Style),
        GCW_ATOM => Some(ClassField::Atom),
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
        ClassField::Atom => Err(unsupported(API, User32Case::OtherClassIndex)),
    }
}

/// # 契約
/// - 拒む: GCL_HICON・GCL_STYLE・GCW_ATOM の他の番号、測っていない印のある様式は `Unsupported`
/// - 後: クラスのアイコンか様式かアトム。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests infostyle::the_default_host_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests classstyle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_class_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClassLongA";
    let field = class_field(index).ok_or(unsupported(API, User32Case::OtherClassIndex))?;
    let atom = match super::super::api::window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window.atom,
        Err(reply) => return Ok(reply),
    };
    let class = ctx.dll().local.classes.get(&atom).ok_or(unsupported(API, User32Case::WindowWithoutClass))?;
    match field {
        ClassField::Icon => Ok(Reply::Return(class.icon)),
        ClassField::Style if measured_style(class.style) => Ok(Reply::Return(class.style)),
        ClassField::Style => Err(unsupported(API, User32Case::UnmeasuredClassStyle)),
        ClassField::Atom => Ok(Reply::Return(u32::from(atom))),
    }
}

#[cfg(kani)]
mod proofs;
