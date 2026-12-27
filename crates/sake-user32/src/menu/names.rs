//! 項目の名前を読む GetMenuStringA・GetMenuStringW。
//!
//! Windows 実機 (guest/menuwide.golden) で測った規則:
//! - 答えは写した単位の数 (大きさが 0 なら名前の長さで、何も書かない)。入れ物に収まらない分は切って 0 で終える。
//! - 大きさ -1 は限りなしで、A は名前の全てを写す。W は名前を写さず、初めの単位と、名前の長さの所の単位だけを 0 にする (答えは名前の長さ)。
//! - 名前の無い項目 (区切りとビットマップ) は 0 と空の文字列。
//! - 無い番号と範囲の外の位置は 0 と ERROR_MENU_ITEM_NOT_FOUND、メニューでないハンドルは 0 と ERROR_INVALID_PARAMETER で、どちらも
//!   入れ物があれば空の文字列を書く。
//! - 旗は MF_BYPOSITION の他を見ない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use crate::frame::FirstUse;
use sake::win::args::{DataLength, Flags, Hmenu, MenuItem};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use crate::menu::state::{MF_BYPOSITION, find};
use crate::text::Text;

/// 名前を読む関数。
pub static APIS: [Api; 2] = [
    row!(User32, "GetMenuStringA", get_menu_string_a, FirstUse::CALLED),
    row!(User32, "GetMenuStringW", portable get_menu_string_w, FirstUse::CALLED),
];

/// # 契約
/// - 拒む: [`get`] の拒むもの
/// - 後: [`get`] の ANSI の形 @test(sake::guests menuwide::the_default_host_matches_windows) @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn get_menu_string_a(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    get(ctx, "GetMenuStringA", text, args)
}

/// # 契約
/// - 拒む: [`get`] の拒むもの
/// - 後: [`get`] の UTF-16 の形 @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn get_menu_string_w(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Reply, End> {
    get(ctx, "GetMenuStringW", Text::Wide, args)
}

/// `units` 単位の名前と終わりの 0 のバイト `bytes` のうち、大きさ `capacity` の入れ物へ書く所 (入れ物の初めからの距離と、バイト)。
///
/// # 契約
/// - 後: 限りの無い W は初めの単位と名前の長さの所の 0 だけ、他は `bytes` の全て (空なら何も無い) @test(sake::guests menuwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (切り分けるだけ)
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
/// - 拒む: 大きさが 0 でない NULL の入れ物、-1 の他の負の大きさ、名前を sake が知らないシステムメニューの項目、kome の失敗なら `End`
/// - 後: 写した単位の数 (大きさが 0 なら名前の長さ)。無い項目は ERROR_MENU_ITEM_NOT_FOUND、メニューでないハンドルは ERROR_INVALID_PARAMETER で 0 (入れ物には空の文字列)。書けない入れ物なら access violation の答え @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, (menu, item, out, size, flags): (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Reply, End> {
    if out.get() == 0 && size.0 != 0 {
        return Err(unsupported(api, User32Case::NullBufferNonzeroSize));
    }
    let capacity = match size.0 {
        u32::MAX => None,
        _ => Some(usize::try_from(size.0.cast_signed()).map_err(|_| unsupported(api, User32Case::NegativeSize))?),
    };
    let menus = &ctx.dll().menus;
    let found = if menus.get(menu.0).is_none() {
        Err(WinError::INVALID_PARAMETER)
    } else {
        find(menus, menu.0, item.0, flags.0 & MF_BYPOSITION != 0).and_then(|(owner, index)| menus.item(owner, index)).ok_or(WinError::MENU_ITEM_NOT_FOUND)
    };
    if found.is_ok_and(super::Item::unnamed) {
        return Err(unsupported(api, User32Case::SystemItemName));
    }
    let name = match found {
        Ok(item) => item.name(),
        // 無い項目には空の名前を写し、失敗は下で返す。
        Err(_missing) => &[],
    };
    let copied = text.copy(name, capacity);
    let error = found.err();
    for (from, bytes) in written(text, capacity, copied.written, &copied.bytes) {
        if let Err(reply) = ctx.write_or_raise(out.wrapping_add(from), bytes)? {
            return Ok(reply);
        }
    }
    if let Some(error) = error {
        return ctx.fail(error, 0);
    }
    let answer = if size.0 == 0 { copied.length } else { copied.written };
    Ok(Reply::Return(u32::try_from(answer).map_err(|_| unsupported(api, User32Case::NameTooLong))?))
}
