//! メニューを作って項目を足し替える CreateMenu・CreatePopupMenu・AppendMenuA・W・InsertMenuA・W・ModifyMenuA・W (AnimeGameSystem の体験版は、
//! ウィンドウを作ってからメニューの「セーブ」「ロード」などの項目を、作ったサブメニューの項目に取り替える)。
//!
//! Windows 実機 (guest/menufields.golden・menuchange.golden) で測った規則 (旗の読み方は [`flagged`]):
//! - 項目の種類は旗の MFT_* のビット、状態は MF_GRAYED・MF_DISABLED・MF_CHECKED・MF_HILITE。他の旗は見ない。
//! - 名前の値は種類で読み分ける ([`typed`]): ビットマップ、読まない (区切りと持ち主が描くもの)、名前 (NULL なら区切りになる)。持ち主が描く項目の
//!   値はデータになる。
//! - MF_POPUP の番号はサブメニューで、項目の番号もそのハンドル。0 は番号 0 のただの項目、メニューでない値は番号だけが付いて TRUE でも
//!   最後のエラーが ERROR_INVALID_MENU_HANDLE。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, FirstUse, TRUE, api, unsupported};
use crate::win::args::{Flags, Hmenu, MenuItem};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::menu::info::typed_fields;
use crate::win::user32::menu::item::{Fields, Item, KINDS, Kind, MFT_OWNERDRAW, ItemState};
use crate::win::user32::menu::state::{MF_BYPOSITION, find};
use crate::win::user32::menu::{Menu, is_bar};
use crate::win::user32::text::Text;

/// メニューを作る・項目を足し替える関数。
pub static APIS: [Api; 9] = [
    api!(User32, "DestroyMenu", typed destroy_menu),
    api!(User32, "CreateMenu", typed create_menu, FirstUse::CALLED),
    api!(User32, "CreatePopupMenu", typed create_popup_menu, FirstUse::CALLED),
    api!(User32, "AppendMenuA", typed append_menu_a, FirstUse::CALLED),
    api!(User32, "AppendMenuW", typed append_menu_w, FirstUse::CALLED),
    api!(User32, "InsertMenuA", typed insert_menu_a, FirstUse::CALLED),
    api!(User32, "InsertMenuW", typed insert_menu_w, FirstUse::CALLED),
    api!(User32, "ModifyMenuA", typed modify_menu_a, FirstUse::CALLED),
    api!(User32, "ModifyMenuW", typed modify_menu_w, FirstUse::CALLED),
];

/// サブメニューの項目を足す旗 (MF_POPUP)。
const MF_POPUP: u32 = 0x0010;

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
pub(super) fn ending_of(user: &User, menu: u32) -> Result<Ending, User32Case> {
    let mut system = false;
    let mut bar = false;
    for window in user.windows.values() {
        system |= window.system_menu.is_some_and(|placed| placed.get() == menu);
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu,)) -> Result<Reply, End>)]
fn destroy_menu(ctx: &mut Ctx<'_, '_, User>, (menu,): (Hmenu,)) -> Result<Reply, End> {
    if ctx.dll().menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    match ending_of(ctx.dll(), menu.0).map_err(|case| unsupported("DestroyMenu", case))? {
        Ending::KeepsRow => ctx.dll_mut().menus.destroy_attached(menu.0),
        Ending::Gone => ctx.dll_mut().menus.destroy(menu.0),
    }
    Ok(Reply::Return(TRUE))
}

/// 旗 `flags`・番号 `id`・名前の値 `name` の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Flagged {
    /// 書き換える欄。
    fields: Fields,
    /// MF_POPUP の値がメニューでなかったか (答えは TRUE のまま、最後のエラーを ERROR_INVALID_MENU_HANDLE にする)。
    missing: bool,
}

/// AppendMenuA などの引数の項目の欄。
///
/// # 契約
/// - 拒む: [`typed_fields`] の拒むものなら `End`
/// - 後: 種類は旗の MFT_*、状態は [`ItemState::flagged`]、番号は `id`。MF_POPUP は `id` がメニューならサブメニューにし、他なら前のサブメニューを外す。持ち主が描く項目のデータは `name` @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, (Flags, MenuItem, Va)) -> Result<Flagged, End>)]
fn flagged(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, (flags, id, name): (Flags, MenuItem, Va)) -> Result<Flagged, End> {
    let kind = Kind::of(flags.0 & KINDS).ok_or(crate::win::state("種類のビットだけの種類"))?;
    let popup = flags.0 & MF_POPUP != 0;
    let sub = (popup && ctx.dll().menus.get(id.0).is_some()).then_some(id.0);
    let typed = typed_fields(ctx, api, text, kind, name.get())?;
    let data = kind.has(MFT_OWNERDRAW).then_some(name.get());
    let fields = Fields { id: Some(id.0), sub: popup.then_some(sub.unwrap_or(0)), state: Some(ItemState::flagged(flags.0)), data, ..typed };
    Ok(Flagged { fields, missing: popup && id.0 != 0 && sub.is_none() })
}

/// 項目を替え終えた答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: TRUE。MF_POPUP の値がメニューでなかった (`missing`) なら最後のエラーを ERROR_INVALID_MENU_HANDLE にし、他は変えない @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, bool) -> Result<Reply, End>)]
fn finished(ctx: &mut Ctx<'_, '_, User>, missing: bool) -> Result<Reply, End> {
    if missing { ctx.fail(WinError::INVALID_MENU_HANDLE, TRUE) } else { Ok(Reply::Return(TRUE)) }
}

/// 項目を足す: `before` の番号か位置 (旗の MF_BYPOSITION) の項目の前に、無ければ渡したメニューの最後に。
///
/// # 契約
/// - 拒む: [`flagged`] の拒むもの、輪になるサブメニュー、kome の失敗なら `End`
/// - 後: [`flagged`] の新しい項目を足して [`finished`]。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuedit::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, u32, Option<u32>, (Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn insert(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, menu: u32, before: Option<u32>, (flags, id, name): (Flags, MenuItem, Va)) -> Result<Reply, End> {
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let found = before.and_then(|before| find(&ctx.dll().menus, menu, before, flags.0 & MF_BYPOSITION != 0));
    let (owner, index) = found.unwrap_or((menu, usize::MAX));
    let Flagged { fields, missing } = flagged(ctx, api, text, (flags, id, name))?;
    ctx.dll_mut().menus.insert_item(owner, index, Item::new(fields)).map_err(|case| unsupported(api, case))?;
    finished(ctx, missing)
}

/// 項目を替える前の確かめ: メニュー `menu` の、番号か位置 (旗 `flags` の MF_BYPOSITION) `item` の項目を、`bar` を拒む理由にして探す。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目は `api` の `bar`。kome の失敗なら `End`
/// - 後: 項目を持つメニューと位置。メニューでなければ ERROR_INVALID_MENU_HANDLE、項目が無ければ ERROR_MENU_ITEM_NOT_FOUND で FALSE の答え @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って探すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hmenu, MenuItem, Flags), User32Case) -> Result<Result<(u32, usize), Reply>, End>)]
pub(super) fn changeable(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (menu, item, flags): (Hmenu, MenuItem, Flags), bar: User32Case) -> Result<Result<(u32, usize), Reply>, End> {
    if ctx.dll().menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE).map(Err);
    }
    let Some((owner, index)) = find(&ctx.dll().menus, menu.0, item.0, flags.0 & MF_BYPOSITION != 0) else {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE).map(Err);
    };
    if is_bar(ctx, owner) {
        return Err(unsupported(api, bar));
    }
    Ok(Ok((owner, index)))
}

/// 項目を替える。
///
/// # 契約
/// - 拒む: [`flagged`] の拒むもの、ウィンドウのメニューの行の項目を替えること、輪になるサブメニュー、kome の失敗なら `End`
/// - 後: 番号か位置の項目の欄を [`flagged`] のものに替えて [`finished`] (印の絵・データ・サブメニューは、旗が替えなければ前のまま)。項目が無ければ ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuedit::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, (Hmenu, MenuItem), (Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn modify(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, (menu, at): (Hmenu, MenuItem), (flags, id, name): (Flags, MenuItem, Va)) -> Result<Reply, End> {
    let (owner, index) = match changeable(ctx, api, (menu, at, flags), User32Case::ModifyMenuBarItem)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let Flagged { fields, missing } = flagged(ctx, api, text, (flags, id, name))?;
    ctx.dll_mut().menus.change_item(owner, index, fields).map_err(|case| unsupported(api, case))?;
    finished(ctx, missing)
}

/// # 契約
/// - 拒む: [`insert`] の拒むもの
/// - 後: [`insert`] の ANSI の形 位置の旗を見ず、いつも最後に足す @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`insert`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn append_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, flags, id, name): (Hmenu, Flags, MenuItem, Va)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    insert(ctx, "AppendMenuA", text, menu.0, None, (flags, id, name))
}

/// # 契約
/// - 拒む: [`insert`] の拒むもの
/// - 後: [`insert`] の UTF-16 の形 位置の旗を見ず、いつも最後に足す @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`insert`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn append_menu_w(ctx: &mut Ctx<'_, '_, User>, (menu, flags, id, name): (Hmenu, Flags, MenuItem, Va)) -> Result<Reply, End> {
    insert(ctx, "AppendMenuW", Text::Wide, menu.0, None, (flags, id, name))
}

/// # 契約
/// - 拒む: [`insert`] の拒むもの
/// - 後: [`insert`] の ANSI の形 @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`insert`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn insert_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    insert(ctx, "InsertMenuA", text, menu.0, Some(at.0), (flags, id, name))
}

/// # 契約
/// - 拒む: [`insert`] の拒むもの
/// - 後: [`insert`] の UTF-16 の形 @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`insert`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn insert_menu_w(ctx: &mut Ctx<'_, '_, User>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End> {
    insert(ctx, "InsertMenuW", Text::Wide, menu.0, Some(at.0), (flags, id, name))
}

/// # 契約
/// - 拒む: [`modify`] の拒むもの
/// - 後: [`modify`] の ANSI の形 @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`modify`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn modify_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    modify(ctx, "ModifyMenuA", text, (menu, at), (flags, id, name))
}

/// # 契約
/// - 拒む: [`modify`] の拒むもの
/// - 後: [`modify`] の UTF-16 の形 @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`modify`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End>)]
fn modify_menu_w(ctx: &mut Ctx<'_, '_, User>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, MenuItem, Va)) -> Result<Reply, End> {
    modify(ctx, "ModifyMenuW", Text::Wide, (menu, at), (flags, id, name))
}
