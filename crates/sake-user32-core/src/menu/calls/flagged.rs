//! メニューを作って項目を足し替える CreateMenu・CreatePopupMenu・AppendMenuA・W・InsertMenuA・W・ModifyMenuA・W (AnimeGameSystem の体験版は、
//! ウィンドウを作ってからメニューの「セーブ」「ロード」などの項目を、作ったサブメニューの項目に取り替える)。
//!
//! Windows 実機 (guest/menufields.golden・menuchange.golden) で測った規則 (旗の読み方は [`flagged`]):
//! - 項目の種類は旗の MFT_* のビット、状態は MF_GRAYED・MF_DISABLED・MF_CHECKED・MF_HILITE。他の旗は見ない。
//! - 名前の値は種類で読み分ける ([`typed`]): ビットマップ、読まない (区切りと持ち主が描くもの)、名前 (NULL なら区切りになる)。持ち主が描く項目の
//!   値はデータになる。
//! - MF_POPUP の番号はサブメニューで、項目の番号もそのハンドル。0 は番号 0 のただの項目、メニューでない値は番号だけが付いて TRUE でも
//!   最後のエラーが ERROR_INVALID_MENU_HANDLE。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Hmenu, MenuItem};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PointerId;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::items::typed_fields;
use super::{Editing, refused};
use crate::cases::User32Case;
use crate::menu::At;
use crate::menu::item::{Fields, Item, ItemState, KINDS, Kind, MFT_OWNERDRAW};
use crate::text::Text;

/// サブメニューの項目を足す旗 (MF_POPUP)。
const MF_POPUP: u32 = 0x0010;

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
/// - 拒む: [`typed_fields`] の拒むものなら拒む
/// - 後: 種類は旗の MFT_*、状態は [`ItemState::flagged`]、番号は `id`。MF_POPUP は `id` がメニューならサブメニューにし、他なら前のサブメニューを外す。持ち主が描く項目のデータは `name` @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
fn flagged(view: &mut Editing<'_>, text: Text, (flags, id, name): (Flags, MenuItem, Va)) -> Result<Flagged, Halt> {
    let kind = Kind::of(flags.0 & KINDS).ok_or(Halt::Broken(Broken::State("種類のビットだけの種類")))?;
    let popup = flags.0 & MF_POPUP != 0;
    let sub = (popup && view.menus.get(id.0).is_some()).then_some(id.0);
    let typed = typed_fields(&mut view.guest, text, kind, name.get())?;
    let data = kind.has(MFT_OWNERDRAW).then_some(name.get());
    let fields = Fields { id: Some(id.0), sub: popup.then_some(sub.absent(Absent::Omitted, 0)), state: Some(ItemState::flagged(flags.0)), data, ..typed };
    Ok(Flagged { fields, missing: popup && id.0 != 0 && sub.is_none() })
}

/// 項目を替え終えた答え。
///
/// # 契約
/// - 拒む: 拒む
/// - 後: TRUE。MF_POPUP の値がメニューでなかった (`missing`) なら最後のエラーを ERROR_INVALID_MENU_HANDLE にし、他は変えない @test(sake::guests menuchange::the_default_host_matches_windows)
const fn finished(missing: bool) -> Answer {
    if missing { Answer::fail(WinError::INVALID_MENU_HANDLE, TRUE) } else { Answer::new(TRUE) }
}

/// 項目を足す: `before` の番号か位置 (旗の MF_BYPOSITION) の項目の前に、無ければ渡したメニューの最後に。
///
/// # 契約
/// - 拒む: [`flagged`] の拒むもの、輪になるサブメニュー、拒む
/// - 後: [`flagged`] の新しい項目を足して [`finished`]。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuedit::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
fn insert(mut view: Editing<'_>, text: Text, menu: u32, before: Option<u32>, (flags, id, name): (Flags, MenuItem, Va)) -> Result<Answer, Halt> {
    if view.menus.get(menu).is_none() {
        return Ok(Answer::fail(WinError::INVALID_MENU_HANDLE, FALSE));
    }
    let found = before.and_then(|before| view.menus.locate(menu, At::flagged(before, flags)));
    let (owner, index) = found.absent(Absent::NotFound, (menu, usize::MAX));
    let Flagged { fields, missing } = flagged(&mut view, text, (flags, id, name))?;
    view.menus.insert_item(owner, index, Item::new(fields)).map_err(refused)?;
    Ok(finished(missing))
}

/// 項目を替える前の確かめ: メニュー `menu` の、番号か位置 (旗 `flags` の MF_BYPOSITION) `item` の項目を、`bar` を拒む理由にして探す。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目は `api` の `bar`。拒む
/// - 後: 項目を持つメニューと位置。メニューでなければ ERROR_INVALID_MENU_HANDLE、項目が無ければ ERROR_MENU_ITEM_NOT_FOUND で FALSE の答え @test(sake::guests menuchange::the_default_host_matches_windows)
fn changeable(view: &Editing<'_>, (menu, item, flags): (Hmenu, MenuItem, Flags), bar: User32Case) -> Result<Result<(u32, usize), Answer>, Halt> {
    if view.menus.get(menu.0).is_none() {
        return Ok(Err(Answer::fail(WinError::INVALID_MENU_HANDLE, FALSE)));
    }
    let Some((owner, index)) = view.menus.locate(menu.0, At::flagged(item.0, flags)) else {
        return Ok(Err(Answer::fail(WinError::MENU_ITEM_NOT_FOUND, FALSE)));
    };
    if view.bars.holds(owner) {
        return Err(refused(bar));
    }
    Ok(Ok((owner, index)))
}

/// 項目を替える。
///
/// # 契約
/// - 拒む: [`flagged`] の拒むもの、ウィンドウのメニューの行の項目を替えること、輪になるサブメニュー、拒む
/// - 後: 番号か位置の項目の欄を [`flagged`] のものに替えて [`finished`] (印の絵・データ・サブメニューは、旗が替えなければ前のまま)。項目が無ければ ERROR_MENU_ITEM_NOT_FOUND、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menuedit::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
fn modify(mut view: Editing<'_>, text: Text, (menu, at): (Hmenu, MenuItem), (flags, id, name): (Flags, MenuItem, Va)) -> Result<Answer, Halt> {
    let (owner, index) = match changeable(&view, (menu, at, flags), User32Case::ModifyMenuBarItem)? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let Flagged { fields, missing } = flagged(&mut view, text, (flags, id, name))?;
    view.menus.change_item(owner, index, fields).map_err(refused)?;
    Ok(finished(missing))
}

/// `AppendMenuA`。
///
/// # Errors
///
/// [`insert`] の失敗。
///
/// # 契約
/// - 後: [`insert`] の ANSI の形 @test(flagged_items_are_added_and_changed) @test(sake::guests menufields::the_default_host_matches_windows)
pub fn append_menu_a(view: Editing<'_>, (menu, flags, id, name): (Hmenu, Flags, PointerId, Va)) -> Result<Answer, Halt> {
    let text = view.ansi();
    insert(view, text, menu.0, None, (flags, MenuItem(id.0), name))
}

/// `AppendMenuW`。
///
/// # Errors
///
/// [`insert`] の失敗。
///
/// # 契約
/// - 後: [`insert`] の UTF-16 の形 @test(flagged_items_are_added_and_changed) @test(sake::guests menuwide::the_default_host_matches_windows)
pub fn append_menu_w(view: Editing<'_>, (menu, flags, id, name): (Hmenu, Flags, PointerId, Va)) -> Result<Answer, Halt> {
    insert(view, Text::Wide, menu.0, None, (flags, MenuItem(id.0), name))
}

/// `InsertMenuA`。
///
/// # Errors
///
/// [`insert`] の失敗。
///
/// # 契約
/// - 後: [`insert`] の ANSI の形 @test(flagged_items_are_added_and_changed) @test(sake::guests menufields::the_default_host_matches_windows)
pub fn insert_menu_a(view: Editing<'_>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, PointerId, Va)) -> Result<Answer, Halt> {
    let text = view.ansi();
    insert(view, text, menu.0, Some(at.0), (flags, MenuItem(id.0), name))
}

/// `InsertMenuW`。
///
/// # Errors
///
/// [`insert`] の失敗。
///
/// # 契約
/// - 後: [`insert`] の UTF-16 の形 @test(flagged_items_are_added_and_changed) @test(sake::guests menuwide::the_default_host_matches_windows)
pub fn insert_menu_w(view: Editing<'_>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, PointerId, Va)) -> Result<Answer, Halt> {
    insert(view, Text::Wide, menu.0, Some(at.0), (flags, MenuItem(id.0), name))
}

/// `ModifyMenuA`。
///
/// # Errors
///
/// [`modify`] の失敗。
///
/// # 契約
/// - 後: [`modify`] の ANSI の形 @test(flagged_items_are_added_and_changed) @test(sake::guests menufields::the_default_host_matches_windows)
pub fn modify_menu_a(view: Editing<'_>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, PointerId, Va)) -> Result<Answer, Halt> {
    let text = view.ansi();
    modify(view, text, (menu, at), (flags, MenuItem(id.0), name))
}

/// `ModifyMenuW`。
///
/// # Errors
///
/// [`modify`] の失敗。
///
/// # 契約
/// - 後: [`modify`] の UTF-16 の形 @test(flagged_items_are_added_and_changed) @test(sake::guests menuwide::the_default_host_matches_windows)
pub fn modify_menu_w(view: Editing<'_>, (menu, at, flags, id, name): (Hmenu, MenuItem, Flags, PointerId, Va)) -> Result<Answer, Halt> {
    modify(view, Text::Wide, (menu, at), (flags, MenuItem(id.0), name))
}
