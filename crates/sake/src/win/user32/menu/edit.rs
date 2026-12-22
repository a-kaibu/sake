//! メニューを作って項目を足し替える CreateMenu・CreatePopupMenu・InsertMenuA・ModifyMenuA (AnimeGameSystem の体験版は、
//! ウィンドウを作ってからメニューの「セーブ」「ロード」などの項目を、作ったサブメニューの項目に取り替える)。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::menu::{Menu, Target};
use crate::win::user32::menu::insert::{is_bar, new_item};
use crate::win::user32::menu::state::locate;

/// メニューを作る・項目を足し替える関数。
pub static APIS: [Api; 5] = [
    api!(User32, "DestroyMenu", destroy_menu),
    api!(User32, "CreateMenu", create_menu, crate::win::api::FirstUse::CALLED),
    api!(User32, "CreatePopupMenu", create_popup_menu, crate::win::api::FirstUse::CALLED),
    api!(User32, "InsertMenuA", insert_menu_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "ModifyMenuA", modify_menu_a, crate::win::api::FirstUse::CALLED),
];

/// 位置で項目を探す旗 (MF_BYPOSITION)。
const MF_BYPOSITION: u32 = 0x0400;

/// 項目の無いメニューを作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 項目の無い新しいメニューのハンドル (最後のエラーは変えない) @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数は無い (新しいハンドルを作るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, User>) -> Result<Reply, End> {
    ctx.dll_mut().menus.insert(Menu::default()).map(|menu| Reply::Return(menu.get())).ok_or(End::Limit(kome::Resource::HostMemory))
}

/// # 契約
/// - 拒む: [`create`] と同じ
/// - 後: [`create`] と同じ @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数は無い (新しいハンドルを作るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn create_menu(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    create(ctx)
}

/// # 契約
/// - 拒む: [`create`] と同じ
/// - 後: [`create`] と同じ @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数は無い (新しいハンドルを作るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn create_popup_menu(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    create(ctx)
}

/// DestroyMenu の壊し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ending {
    /// ウィンドウのメニュー: 項目を行に残して壊す。
    KeepsRow,
    /// 他のメニュー: 何も残さずに壊す。
    Gone,
}

/// システムメニューか `system`、他のメニューのサブメニューか `submenu`、ウィンドウのメニューか `bar` のメニューの壊し方。
///
/// # 契約
/// - 拒む: システムメニューと、他のメニューのサブメニュー (壊した後の項目の振る舞いを Windows で測っていない) は、その場合 @kani(user_destroyed_menu_ending)
/// - 後: ウィンドウのメニューなら [`Ending::KeepsRow`]、他は [`Ending::Gone`] @kani(user_destroyed_menu_ending) @test(sake::guests formbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 三つの真偽のどの組でも (場合を分けるだけ)
#[flux_rs::spec(fn(bool, bool, bool) -> Result<Ending, User32Case>)]
pub(super) const fn ending(system: bool, submenu: bool, bar: bool) -> Result<Ending, User32Case> {
    match (system, submenu, bar) {
        (true, _, _) => Err(User32Case::DestroySystemMenu),
        (false, true, _) => Err(User32Case::DestroySubmenu),
        (false, false, true) => Ok(Ending::KeepsRow),
        (false, false, false) => Ok(Ending::Gone),
    }
}

/// メニュー `menu` を DestroyMenu が壊すときの [`ending`]。
///
/// # 契約
/// - 拒む: [`ending`] の拒むメニュー
/// - 後: `menu` の壊し方 @test(destroying_a_system_menu_or_a_submenu_is_refused)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, u32) -> Result<Ending, User32Case>)]
pub(super) fn ending_of(user: &User, menu: u32) -> Result<Ending, User32Case> {
    let mut system = false;
    let mut bar = false;
    for window in user.windows.values() {
        system |= window.system_menu.is_some_and(|system| system.get() == menu);
        bar |= window.menu.as_ref().is_some_and(|placed| placed.handle == menu);
    }
    ending(system, user.menus.is_submenu(menu), bar)
}

/// # 契約
/// - 拒む: [`ending_of`] の拒むメニュー、kome の失敗なら `End`
/// - 後: メニューとサブメニューを (入れ子まで) 壊して TRUE。ウィンドウのメニューでも壊し、GetMenu は壊したハンドルを返し、行は [`crate::win::user32::menu::Menus::destroy_attached`] のとおり残る (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests vclform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn destroy_menu(ctx: &mut Ctx<'_, '_, User>, (menu,): (u32,)) -> Result<Reply, End> {
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    match ending_of(ctx.dll(), menu).map_err(|case| unsupported("DestroyMenu", case))? {
        Ending::KeepsRow => ctx.dll_mut().menus.destroy_attached(menu),
        Ending::Gone => ctx.dll_mut().menus.destroy(menu),
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`new_item`] と [`locate`] の拒むもの、ウィンドウのメニューの行へ足すこと、kome の失敗なら `End`
/// - 後: 番号の項目の前か位置の前に (無ければ渡したメニューの最後に) [`new_item`] の項目を足して TRUE (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn insert_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags, id, name): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "InsertMenuA";
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let by_position = flags & MF_BYPOSITION != 0;
    // 位置 -1 はメニューの最後 (guest/menuedit.golden の insert.last)。
    let found = if by_position && item == u32::MAX { None } else { locate(ctx, API, menu, item, by_position)? };
    let (owner, index) = found.unwrap_or((menu, usize::MAX));
    if is_bar(ctx, owner) {
        return Err(unsupported(API, User32Case::InsertIntoMenuBar));
    }
    let entry = new_item(ctx, API, flags & !MF_BYPOSITION, id, name)?;
    ctx.dll_mut().menus.insert_item(owner, index, entry).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`new_item`] と [`locate`] の拒むもの、ウィンドウのメニューの行の項目を替えること、データのある項目かサブメニューの項目を区切りに替えること、番号のあるサブメニューの項目を替えること、kome の失敗なら `End`
/// - 後: 番号か位置の項目を [`new_item`] の項目に取り替えて TRUE (印は引き継がない。サブメニューの項目は [`crate::win::user32::menu::Menus::replace_item`] のとおり 、最後のエラーは変えない)。項目が無ければ ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn modify_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags, id, name): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ModifyMenuA";
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let Some((owner, index)) = locate(ctx, API, menu, item, flags & MF_BYPOSITION != 0)? else {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE);
    };
    if is_bar(ctx, owner) {
        return Err(unsupported(API, User32Case::ModifyMenuBarItem));
    }
    let entry = new_item(ctx, API, flags & !MF_BYPOSITION, id, name)?;
    if let Some(before) = ctx.dll().menus.get(owner).and_then(|menu| menu.items.get(index))
        && (before.data != 0 || matches!((before.target, entry.target), (Target::Popup(_), Target::Separator(_))))
    {
        return Err(unsupported(API, User32Case::ModifyDataOrPopupToSeparator));
    }
    if ctx.dll().menus.get(owner).and_then(|menu| menu.items.get(index)).is_some_and(|before| matches!(before.target, Target::Linked { .. })) {
        return Err(unsupported(API, User32Case::ModifyLinkedItem));
    }
    ctx.dll_mut().menus.replace_item(owner, index, entry).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Return(TRUE))
}
