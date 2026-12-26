//! MENUITEMINFO で項目を差し込む・書き換える・読む関数 (InsertMenuItemA・W、SetMenuItemInfoA・W、GetMenuItemInfoA・W)。
//!
//! Windows 実機 (guest/menuquery.golden・menufields.golden・menuchange.golden) で測った規則:
//! - cbSize は 44 と 48 だけを受ける。知らない欄の旗、MIIM_TYPE と MIIM_STRING・MIIM_BITMAP・MIIM_FTYPE の組、知らない種類と状態のビットは
//!   FALSE と ERROR_INVALID_PARAMETER で、何も変えない。
//! - MIIM_TYPE は種類と一緒に、dwTypeData を種類で読み分ける ([`typed`])。
//! - 差し込みは空の項目への書き換えと同じ ([`Item::apply`])。
//! - 番号 (MF_BYCOMMAND) の差し込みは見つけた項目の前、無ければ最後。位置が項目の数を超えれば最後。
//! - 読む関数は、頼まれた欄と hSubMenu (頼まれなければ 0) を書く。MIIM_TYPE はビットマップのある項目なら dwTypeData をビットマップにし、名前を写さなかったとき
//!   (区切り・持ち主が描くもの・大きさが 1 以下・空の名前) は 0 にする。MIIM_STRING は入れ物があって大きさが 0 でなければ番地を残し、写した長さ (入れ物が無ければ名前の長さ) を cch に書く。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::frame::FirstUse;
use sake::win::args::{Bool32, Hmenu, MenuItem};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use crate::menu::item::{Fields, Item, Kind, Label, MFT_BITMAP, MFT_OWNERDRAW, MFT_RIGHTORDER, MFT_SEPARATOR, Marks, ItemState};
use crate::menu::is_bar;
use crate::menu::state::find;
use crate::text::{Copied, Text};

/// MENUITEMINFO の関数。
pub static APIS: [Api; 6] = [
    row!(User32, "InsertMenuItemA", insert_menu_item_a, FirstUse::CALLED),
    row!(User32, "InsertMenuItemW", insert_menu_item_w, FirstUse::CALLED),
    row!(User32, "SetMenuItemInfoA", set_menu_item_info_a, FirstUse::CALLED),
    row!(User32, "SetMenuItemInfoW", set_menu_item_info_w, FirstUse::CALLED),
    row!(User32, "GetMenuItemInfoA", get_menu_item_info_a, FirstUse::CALLED),
    row!(User32, "GetMenuItemInfoW", get_menu_item_info_w, FirstUse::CALLED),
];

/// fMask の欄の旗。
const MIIM_STATE: u32 = 0x0001;
/// fMask の、番号。
const MIIM_ID: u32 = 0x0002;
/// fMask の、サブメニュー。
const MIIM_SUBMENU: u32 = 0x0004;
/// fMask の、印の絵。
const MIIM_CHECKMARKS: u32 = 0x0008;
/// fMask の、種類と dwTypeData。
const MIIM_TYPE: u32 = 0x0010;
/// fMask の、データ。
const MIIM_DATA: u32 = 0x0020;
/// fMask の、名前。
const MIIM_STRING: u32 = 0x0040;
/// fMask の、ビットマップ。
const MIIM_BITMAP: u32 = 0x0080;
/// fMask の、種類だけ。
const MIIM_FTYPE: u32 = 0x0100;
/// 旧い欄の旗と新しい欄の旗の全て。
const MIIM_ALL: u32 = 0x01FF;
/// MIIM_TYPE と一緒に使えない旗。
const MIIM_SPLIT: u32 = MIIM_STRING | MIIM_BITMAP | MIIM_FTYPE;
/// hbmpItem の無い MENUITEMINFO の大きさ。
const SHORT_SIZE: u32 = 44;
/// hbmpItem のある MENUITEMINFO の大きさ。
const LONG_SIZE: u32 = 48;
/// hbmpItem の無い MENUITEMINFO の語の数。
const SHORT_WORDS: usize = 11;

/// MENUITEMINFO の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Info {
    /// fMask。
    mask: u32,
    /// fType。
    kind: u32,
    /// fState。
    state: u32,
    /// wID。
    id: u32,
    /// hSubMenu。
    sub: u32,
    /// hbmpChecked と hbmpUnchecked。
    marks: Marks,
    /// dwItemData。
    data: u32,
    /// dwTypeData。
    text: u32,
    /// cch。
    length: u32,
    /// hbmpItem。大きさが 44 なら `None`。
    bitmap: Option<u32>,
}

/// 欄の旗 `mask` が使える組か。
///
/// # 契約
/// - 後: 知らない旗が無く、MIIM_TYPE と MIIM_STRING・MIIM_BITMAP・MIIM_FTYPE の組でなければ真 @kani(user_insert_menu_item_shape) @test(sake::guests menuquery::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
const fn usable(mask: u32) -> bool {
    mask & !MIIM_ALL == 0 && (mask & MIIM_TYPE == 0 || mask & MIIM_SPLIT == 0)
}

/// MENUITEMINFO を読む。
///
/// # 契約
/// - 拒む: 読めない MENUITEMINFO、大きさが 44 の MIIM_BITMAP、kome の失敗なら `End`
/// - 後: 大きさが 44 でも 48 でもないか、[`usable`] でない旗なら `None` (何も変えない) @test(sake::guests menuquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Option<Info>, End>)]
fn read(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32) -> Result<Option<Info>, End> {
    let refused = unsupported(api, User32Case::UnreadableMenuItemInfo);
    let process = ctx.core().process;
    let Ok([size, mask, kind, state, id, sub, checked, unchecked, data, text, length]) = abi::read_value::<[u32; SHORT_WORDS]>(process, ctx.env(), Va::new(at)).or_fault()? else {
        return Err(refused);
    };
    let bitmap = match size {
        SHORT_SIZE => None,
        LONG_SIZE => {
            let Ok(bitmap) = abi::read_value::<u32>(process, ctx.env(), Va::new(at.wrapping_add(SHORT_SIZE))).or_fault()? else { return Err(refused) };
            Some(bitmap)
        }
        _ => return Ok(None),
    };
    if !usable(mask) {
        return Ok(None);
    }
    if bitmap.is_none() && mask & MIIM_BITMAP != 0 {
        return Err(unsupported(api, User32Case::ShortInfoBitmap));
    }
    Ok(Some(Info { mask, kind, state, id, sub, marks: Marks { checked, unchecked }, data, text, length, bitmap }))
}

/// 種類 `kind` の dwTypeData が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Typed {
    /// 名前の番地。
    Name,
    /// ビットマップ。
    Bitmap,
    /// 読まない (前の名前とビットマップのまま)。
    Nothing,
}

/// MIIM_TYPE と、AppendMenuA などの旗の、種類 `kind` の値の読み方。
///
/// # 契約
/// - 後: MFT_BITMAP ならビットマップ、区切りと持ち主が描くものは読まず、他は名前 @kani(user_insert_menu_item_shape) @test(sake::guests menuchange::the_default_host_matches_windows) @test(sake::guests menuodd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (ビットを見るだけ)
pub(super) const fn typed(kind: Kind) -> Typed {
    if kind.has(MFT_BITMAP) {
        Typed::Bitmap
    } else if kind.has(MFT_SEPARATOR | MFT_OWNERDRAW) {
        Typed::Nothing
    } else {
        Typed::Name
    }
}

/// 種類 `kind` と、その値 `value` (名前の番地かビットマップ) の欄。
///
/// # 契約
/// - 拒む: 右から左へ並べる種類、[`Text::read`] の拒むものなら `End`
/// - 後: ビットマップの種類は名前を外し、名前の種類はビットマップを外す。区切りと持ち主が描くものは種類だけ @test(sake::guests menuchange::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (写すか、ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, Kind, u32) -> Result<Fields, End>)]
pub(super) fn typed_fields(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, kind: Kind, value: u32) -> Result<Fields, End> {
    let kinds = Fields { kind: Some(ordered(api, kind)?), ..Fields::default() };
    Ok(match typed(kind) {
        Typed::Bitmap => Fields { text: Some(Label::Null), bitmap: Some(value), ..kinds },
        Typed::Name => Fields { text: Some(name(ctx, api, text, value)?), bitmap: Some(0), ..kinds },
        Typed::Nothing => kinds,
    })
}

/// 右から左へ並べる種類を断る。
///
/// # 契約
/// - 拒む: MFT_RIGHTORDER なら `End` (実機はメニューの全体の並びも変え、後の項目にも種類が移る)
/// - 後: `kind` のまま @test(sake::guests menufields::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (ビットを見るだけ)
fn ordered(api: &'static str, kind: Kind) -> Result<Kind, End> {
    if kind.has(MFT_RIGHTORDER) { Err(unsupported(api, User32Case::RightOrderItem)) } else { Ok(kind) }
}

/// 名前の番地 `at` の名前。
///
/// # 契約
/// - 拒む: [`Text::read`] の拒むものなら `End`
/// - 後: NULL は `Null`、他は読んだ名前 @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, u32) -> Result<Label, End>)]
fn name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, at: u32) -> Result<Label, End> {
    if at == 0 { Ok(Label::Null) } else { text.read(ctx, api, at).map(Label::Units) }
}

/// 書き換えに使う、頼まれた種類と状態 (頼まれなければ空)。
///
/// # 契約
/// - 拒む: 頼まれた欄に知らないビットがあれば `None` (実機は、メニューと項目を探す前に ERROR_INVALID_PARAMETER)
/// - 後: 頼まれた欄のままの種類と状態 @kani(user_insert_menu_item_shape) @test(sake::guests menuchange::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (ビットを見るだけ)
const fn words(info: Info) -> Option<(Kind, ItemState)> {
    let kind = Kind::of(if info.mask & (MIIM_TYPE | MIIM_FTYPE) == 0 { 0 } else { info.kind });
    match (kind, ItemState::of(if info.mask & MIIM_STATE == 0 { 0 } else { info.state })) {
        (Some(kind), Some(state)) => Some((kind, state)),
        _ => None,
    }
}

/// MENUITEMINFO の、頼まれた欄。
///
/// # 契約
/// - 拒む: [`typed_fields`] の拒むものなら `End`
/// - 後: 頼まれた欄。メニューでない hSubMenu (NULL の他) なら `None` @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 欄はどの値でも (写すか、ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, Info, (Kind, ItemState)) -> Result<Option<Fields>, End>)]
fn fields(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, info: Info, (kind, state): (Kind, ItemState)) -> Result<Option<Fields>, End> {
    let asked = |flag: u32| info.mask & flag != 0;
    if asked(MIIM_SUBMENU) && info.sub != 0 && ctx.dll().menus.get(info.sub).is_none() {
        return Ok(None);
    }
    let mut fields = if asked(MIIM_TYPE) { typed_fields(ctx, api, text, kind, info.text)? } else { Fields::default() };
    if asked(MIIM_FTYPE) {
        fields.kind = Some(ordered(api, kind)?);
    }
    if asked(MIIM_STRING) {
        fields.text = Some(name(ctx, api, text, info.text)?);
    }
    if asked(MIIM_BITMAP) {
        fields.bitmap = info.bitmap;
    }
    fields.state = asked(MIIM_STATE).then_some(state);
    fields.id = asked(MIIM_ID).then_some(info.id);
    fields.sub = asked(MIIM_SUBMENU).then_some(info.sub);
    fields.marks = asked(MIIM_CHECKMARKS).then_some(info.marks);
    fields.data = asked(MIIM_DATA).then_some(info.data);
    Ok(Some(fields))
}

/// # 契約
/// - 拒む: [`insert`] の拒むもの
/// - 後: [`insert`] の ANSI の形 @test(sake::guests insertmenu::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`insert`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn insert_menu_item_a(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    insert(ctx, "InsertMenuItemA", text, args)
}

/// # 契約
/// - 拒む: [`insert`] の拒むもの
/// - 後: [`insert`] の UTF-16 の形 @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`insert`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn insert_menu_item_w(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    insert(ctx, "InsertMenuItemW", Text::Wide, args)
}

/// 項目を差し込む。
///
/// # 契約
/// - 拒む: [`read`]・[`fields`] の拒むもの、輪になるサブメニュー、kome の失敗なら `End`
/// - 後: 使えない MENUITEMINFO (知らない種類と状態も) は、メニューと項目を探す前に FALSE と ERROR_INVALID_PARAMETER、メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE。他は新しい項目を差し込んで TRUE (最後のエラーは変えない) @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows) @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn insert(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, (menu, item, by_position, info): (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    let (info, words) = match asked(ctx, api, menu, info)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let Some(fields) = fields(ctx, api, text, info, words)? else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let (owner, index) = find(&ctx.dll().menus, menu.0, item.0, by_position.0 != FALSE).absent(Absent::NotFound, (menu.0, usize::MAX));
    ctx.dll_mut().menus.insert_item(owner, index, Item::new(fields)).map_err(|case| unsupported(api, case))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`set`] の拒むもの
/// - 後: [`set`] の ANSI の形 @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn set_menu_item_info_a(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    set(ctx, "SetMenuItemInfoA", text, args)
}

/// # 契約
/// - 拒む: [`set`] の拒むもの
/// - 後: [`set`] の UTF-16 の形 @test(sake::guests menuwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn set_menu_item_info_w(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    set(ctx, "SetMenuItemInfoW", Text::Wide, args)
}

/// 項目を足すか替える MENUITEMINFO と、その種類と状態。
///
/// # 契約
/// - 拒む: [`read`] の拒むものなら `End`
/// - 後: 使えない MENUITEMINFO (知らない種類と状態も) は、メニューを見る前に ERROR_INVALID_PARAMETER、メニューでないハンドルは ERROR_INVALID_MENU_HANDLE @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`read`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hmenu, Va) -> Result<Result<(Info, (Kind, ItemState)), Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, User>, api: &'static str, menu: Hmenu, at: Va) -> Result<Result<(Info, (Kind, ItemState)), Reply>, End> {
    let info = read(ctx, api, at.get())?;
    let Some((info, words)) = info.and_then(|info| words(info).map(|words| (info, words))) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE).map(Err);
    };
    if ctx.dll().menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE).map(Err);
    }
    Ok(Ok((info, words)))
}

/// 項目を書き換える。
///
/// # 契約
/// - 拒む: [`read`]・[`fields`] の拒むもの、ウィンドウのメニューの行の項目の、状態の他の欄、輪になるサブメニュー、kome の失敗なら `End`
/// - 後: 使えない MENUITEMINFO (知らない種類と状態も) は、メニューと項目を探す前に FALSE と ERROR_INVALID_PARAMETER、メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE、無い項目は FALSE と ERROR_MENU_ITEM_NOT_FOUND。他は頼まれた欄を書き換え、外れたサブメニューを壊して TRUE (最後のエラーは変えず、何も送らない)。状態の既定の印は [`Menus::state_written`] @test(sake::guests menustate::the_default_host_matches_windows) @test(sake::guests menuinfo::the_default_host_matches_windows) @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, (menu, item, by_position, info): (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    let (info, words) = match asked(ctx, api, menu, info)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let Some((owner, index)) = find(&ctx.dll().menus, menu.0, item.0, by_position.0 != FALSE) else {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE);
    };
    if info.mask & !MIIM_STATE != 0 && is_bar(ctx, owner) {
        return Err(unsupported(api, User32Case::ModifyMenuBarItem));
    }
    let Some(mut fields) = fields(ctx, api, text, info, words)? else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let mut again = false;
    if let Some(state) = fields.state {
        let (state, refused) = ctx.dll().menus.state_written(owner, index, state);
        fields.state = Some(state);
        again = refused;
    }
    ctx.dll_mut().menus.change_item(owner, index, fields).map_err(|case| unsupported(api, case))?;
    // 既定の項目のあるメニューに既定の印を書くと、書いた上で失敗する (guest/menurandom.golden)。
    if again {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`get`] の拒むもの
/// - 後: [`get`] の ANSI の形 @test(sake::guests menuquery::the_default_host_matches_windows) @test(sake::guests menuquery_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn get_menu_item_info_a(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    let text = Text::narrow(ctx);
    get(ctx, "GetMenuItemInfoA", text, args)
}

/// # 契約
/// - 拒む: [`get`] の拒むもの
/// - 後: [`get`] の UTF-16 の形 @test(sake::guests menuquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn get_menu_item_info_w(ctx: &mut Ctx<'_, '_, User>, args: (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    get(ctx, "GetMenuItemInfoW", Text::Wide, args)
}

/// 項目の、頼まれた欄を書く。
///
/// # 契約
/// - 拒む: [`read`] の拒むもの、名前を頼まれた、名前を sake が知らないシステムメニューの項目、kome の失敗なら `End`
/// - 後: 使えない MENUITEMINFO とメニューでないハンドルは FALSE と ERROR_INVALID_PARAMETER、無い項目は FALSE と ERROR_MENU_ITEM_NOT_FOUND で、何も書かない。他は [`answered`] の欄と名前を書いて TRUE (最後のエラーは変えない)。書けない番地なら access violation の答え @test(sake::guests menuquery::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Text, (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, User>, api: &'static str, text: Text, (menu, item, by_position, at): (Hmenu, MenuItem, Bool32, Va)) -> Result<Reply, End> {
    let info = read(ctx, api, at.get())?;
    let menus = &ctx.dll().menus;
    let (Some(info), true) = (info, menus.get(menu.0).is_some()) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let Some(entry) = find(menus, menu.0, item.0, by_position.0 != FALSE).and_then(|(owner, index)| menus.item(owner, index)) else {
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, FALSE);
    };
    if info.mask & (MIIM_TYPE | MIIM_STRING) != 0 && entry.unnamed() {
        return Err(unsupported(api, User32Case::SystemItemName));
    }
    let (answer, name) = answered(info, entry, text).ok_or(unsupported(api, User32Case::NameTooLong))?;
    if !name.is_empty()
        && let Err(reply) = ctx.write_or_raise(Va::new(info.text), &name)?
    {
        return Ok(reply);
    }
    let words = [answer.kind, answer.state, answer.id, answer.sub, answer.marks.checked, answer.marks.unchecked, answer.data, answer.text, answer.length];
    let bytes = sake::guest::le_bytes(&words).into_iter().chain(answer.bitmap.into_iter().flat_map(u32::to_le_bytes)).collect::<Vec<u8>>();
    // fType から後を書く (cbSize と fMask は読んだまま)。
    match ctx.write_or_raise(at.wrapping_add(8), &bytes)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// 項目 `entry` を読んだ後の MENUITEMINFO の語と、名前の入れ物へ書くバイト。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない名前の長さなら `None`
/// - 後: 頼まれない欄は `info` のまま。hSubMenu は頼まれなければ 0。MIIM_TYPE は種類 (ビットマップのある項目は MFT_BITMAP も) と [`named`] の答え、MIIM_STRING は [`named`] の答え。MIIM_BITMAP と MIIM_TYPE は hbmpItem @test(sake::guests menuquery::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (写すだけ)
fn answered(info: Info, entry: &Item, text: Text) -> Option<(Info, Vec<u8>)> {
    let asked = |flag: u32| info.mask & flag != 0;
    let mut answer = Info { sub: 0, ..info };
    let mut bytes = Vec::new();
    if asked(MIIM_STATE) {
        answer.state = entry.state.bits();
    }
    if asked(MIIM_ID) {
        answer.id = entry.id;
    }
    if asked(MIIM_SUBMENU) {
        answer.sub = entry.sub.absent(Absent::Unset, 0);
    }
    if asked(MIIM_CHECKMARKS) {
        answer.marks = entry.marks;
    }
    if asked(MIIM_DATA) {
        answer.data = entry.data;
    }
    if asked(MIIM_TYPE | MIIM_FTYPE) {
        answer.kind = entry.kind.bits() | if asked(MIIM_TYPE) && entry.bitmap != 0 { MFT_BITMAP } else { 0 };
    }
    if asked(MIIM_TYPE | MIIM_BITMAP) {
        answer.bitmap = info.bitmap.map(|_| entry.bitmap);
    }
    if asked(MIIM_TYPE | MIIM_STRING) {
        (answer.text, answer.length, bytes) = named(info, entry, text)?;
    }
    Some((answer, bytes))
}

/// 名前を頼まれた MENUITEMINFO `info` の、dwTypeData と cch の答えと、名前の入れ物へ書くバイト。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない名前の長さなら `None`
/// - 後: MIIM_TYPE で、ビットマップのある項目はビットマップと名前の長さ、区切りと持ち主が描くものは 0 と名前の長さで、何も書かない。入れ物が無いか大きさが 0 なら 0 と名前の長さ。他は入る分を写し、番地と写した長さ (MIIM_TYPE で写した長さが 0 なら番地も 0) @test(sake::guests menuquery::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (写すだけ)
fn named(info: Info, entry: &Item, text: Text) -> Option<(u32, u32, Vec<u8>)> {
    let typed = info.mask & MIIM_TYPE != 0;
    let kept = typed && (entry.bitmap != 0 || entry.kind.has(MFT_SEPARATOR | MFT_OWNERDRAW));
    let room = if info.text == 0 || kept { 0 } else { sake::guest::host_len(info.length) };
    let Copied { length, written, bytes } = text.copy(entry.name(), Some(room));
    if kept {
        return Some((entry.bitmap, u32::try_from(length).ok()?, bytes));
    }
    if room == 0 {
        return Some((0, u32::try_from(length).ok()?, bytes));
    }
    Some((if typed && written == 0 { 0 } else { info.text }, u32::try_from(written).ok()?, bytes))
}

#[cfg(kani)]
mod proofs;
