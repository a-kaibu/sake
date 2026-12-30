//! 項目の名前を読む GetMenuStringA・GetMenuStringW。
//!
//! Windows 実機 (guest/menuwide.golden) で測った規則:
//! - 答えは写した単位の数 (大きさが 0 なら名前の長さで、何も書かない)。入れ物に収まらない分は切って 0 で終える。
//! - 大きさ -1 は限りなしで、A は名前の全てを写す。W は名前を写さず、初めの単位と、名前の長さの所の単位だけを 0 にする (答えは名前の長さ)。
//! - 名前の無い項目 (区切りとビットマップ) は 0 と空の文字列。
//! - 無い番号と範囲の外の位置は 0 と ERROR_MENU_ITEM_NOT_FOUND、メニューでないハンドルは 0 と ERROR_INVALID_PARAMETER で、どちらも
//!   入れ物があれば空の文字列を書く。
//! - 旗は MF_BYPOSITION の他を見ない。

#[cfg(test)]
mod tests;

use sake_winapi::args::{DataLength, Flags, Hmenu, MenuItem};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Editing, refused};
use crate::cases::User32Case;
use crate::menu::{At, Item};
use crate::text::Text;

/// `units` 単位の名前と終わりの 0 のバイト `bytes` のうち、大きさ `capacity` の入れ物へ書く所 (入れ物の初めからの距離と、バイト)。
///
/// # 契約
/// - 後: 限りの無い W は初めの単位と名前の長さの所の 0 だけ、他は `bytes` の全て (空なら何も無い) @test(sake::guests menuwide::the_default_host_matches_windows)
fn written(text: Text, capacity: Option<usize>, units: usize, bytes: &[u8]) -> Vec<(u32, &[u8])> {
    const END: &[u8] = &[0, 0];
    match (text, capacity, u32::try_from(units.saturating_mul(2))) {
        _ if bytes.is_empty() => Vec::new(),
        (Text::Wide, None, Ok(end)) => vec![(0, END), (end, END)],
        _ => vec![(0, bytes)],
    }
}

/// 項目の名前を入れ物へ写す。
///
/// # 契約
/// - 拒む: 大きさが 0 でない NULL の入れ物、-1 の他の負の大きさ、名前を sake が知らないシステムメニューの項目、拒む
/// - 後: 写した単位の数 (大きさが 0 なら名前の長さ)。無い項目は ERROR_MENU_ITEM_NOT_FOUND、メニューでないハンドルは ERROR_INVALID_PARAMETER で 0 (入れ物には空の文字列)。書けない入れ物なら access violation の答え @test(sake::guests menuwide::the_default_host_matches_windows)
fn get(mut view: Editing<'_>, text: Text, (menu, item, out, size, flags): (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    if out.get() == 0 && size.0 != 0 {
        return Err(refused(User32Case::NullBufferNonzeroSize));
    }
    let capacity = match size.0 {
        u32::MAX => None,
        _ => Some(usize::try_from(size.0.cast_signed()).map_err(|_| refused(User32Case::NegativeSize))?),
    };
    let found = if view.menus.get(menu.0).is_none() {
        Err(WinError::INVALID_PARAMETER)
    } else {
        view.menus.locate(menu.0, At::flagged(item.0, flags)).and_then(|(owner, index)| view.menus.item(owner, index)).ok_or(WinError::MENU_ITEM_NOT_FOUND)
    };
    if found.is_ok_and(Item::unnamed) {
        return Err(refused(User32Case::SystemItemName));
    }
    let name = match found {
        Ok(item) => item.name(),
        // 無い項目には空の名前を写し、失敗は下で返す。
        Err(_missing) => &[],
    };
    let copied = text.copy(name, capacity);
    let error = found.err();
    for (from, bytes) in written(text, capacity, copied.written, &copied.bytes) {
        view.guest.write(out.wrapping_add(from), bytes)?;
    }
    if let Some(error) = error {
        return Ok(Answer::fail(error, 0));
    }
    let answer = if size.0 == 0 { copied.length } else { copied.written };
    Ok(Answer::new(u32::try_from(answer).map_err(|_| refused(User32Case::NameTooLong))?))
}

/// `GetMenuStringA`。
///
/// # Errors
///
/// [`get`] の失敗。
///
/// # 契約
/// - 後: [`get`] の ANSI の形 @test(names_are_read_into_the_buffer) @test(sake::guests insertmenu::the_default_host_matches_windows)
pub fn get_menu_string_a(view: Editing<'_>, args: (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    let text = view.ansi();
    get(view, text, args)
}

/// `GetMenuStringW`。
///
/// # Errors
///
/// [`get`] の失敗。
///
/// # 契約
/// - 後: [`get`] の UTF-16 の形 @test(names_are_read_into_the_buffer) @test(sake::guests menuwide::the_default_host_matches_windows)
pub fn get_menu_string_w(view: Editing<'_>, args: (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    get(view, Text::Wide, args)
}
