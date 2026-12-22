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
pub static APIS: [Api; 4] = [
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
    ctx.dll_mut().menus.insert(Menu::default()).map(Reply::Return).ok_or(End::Limit(kome::Resource::HostMemory))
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
    ctx.dll_mut().menus.insert_item(owner, index, entry).ok_or(unsupported(API, User32Case::DestroyedMenu))?;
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
    ctx.dll_mut().menus.replace_item(owner, index, entry).ok_or(unsupported(API, User32Case::DestroyedMenu))?;
    Ok(Reply::Return(TRUE))
}
