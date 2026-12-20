//! メニューに項目を差し込む InsertMenuItemA と、項目の名前を読む GetMenuStringA (NScripter の体験版は
//! EnumFontFamiliesExA の呼び戻しで、フォントの名前の項目を「フォント」のポップアップの「デフォルト」の前に足す)。
//!
//! Windows 実機 (guest/insertmenu.golden、1252 の画面) で測った規則:
//! - InsertMenuItemA(MIIM_ID | MIIM_TYPE、MFT_STRING) は番号 (MF_BYCOMMAND) なら、その項目 ([`crate::win::user32::menu::Menus::find_command`]
//!   の順で最初のもの、ポップアップの中も) の前に、無い番号なら渡したメニューの最後に足す。位置なら、その位置の前に、
//!   項目の数以上の位置 (-1 も) なら最後に足す。名前は最初の NUL まで (cch は見ない。短くても 0 でも名前の全て)。
//!   TRUE を返し、最後のエラーは変えず、メニューのあるウィンドウの手続きへメッセージを送らない。cbSize が 44 と 48 でなければ
//!   FALSE と ERROR_INVALID_PARAMETER、メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE。
//! - GetMenuStringA は項目 (番号か位置、ポップアップの項目も) の名前を ANSI にして、入れ物の大きさ - 1 バイトまでと NUL を
//!   書き、書いた名前のバイトの数を返す (大きさ 1 は NUL だけで 0)。大きさ 0 なら何も書かずに名前の長さを返す (入れ物が
//!   NULL でも)。無い番号と範囲の外の位置は入れ物の初めに NUL を書いて 0 と ERROR_MENU_ITEM_NOT_FOUND。他は最後のエラーを
//!   変えない。1252 の画面では、かな・漢字は `?` になり、CP932 のバイトから足した名前はそのバイトに戻る。
//!
//! 測っていない使い方 (他の欄と種類、NULL の名前、メニューの行そのものへ差し込むこと、大きさの誤りとメニューでないハンドルの組、
//! NULL の入れ物と 0 でない大きさ (実機は例外)、1252 の表に無い他の文字、932 で CP932 として正しくない名前など) は `Unsupported`。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use crate::win::user32::menu::{Item, Target};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::{ansi, western, western_unit};
use crate::win::error::WinError;
use crate::win::Reply;

/// 項目を差し込む・名前を読む関数。
pub static APIS: [Api; 3] = [
    api!(User32, "InsertMenuA", insert_menu_a),
    api!(User32, "InsertMenuItemA", insert_menu_item_a),
    api!(User32, "GetMenuStringA", get_menu_string_a),
];

/// 番号で項目を探す旗 (MF_BYCOMMAND)。
const MF_BYCOMMAND: u32 = 0x0000;
/// 位置で項目を探す旗 (MF_BYPOSITION)。
const MF_BYPOSITION: u32 = 0x0400;
/// MENUITEMINFOA の fMask の MIIM_ID | MIIM_TYPE (NScripter の形)。
const MIIM_ID_TYPE: u32 = 0x0002 | 0x0010;
/// MENUITEMINFOA の fType の MFT_STRING。
const MFT_STRING: u32 = 0;
/// MENUITEMINFOA の読む語 (cbSize から cch まで)。
const INFO_WORDS: usize = 11;
/// 名前を読む最大のバイトの数。
const NAME_LIMIT: usize = 4096;
/// 1252 の画面で `?` になると測った文字の範囲 (ひらがな・かたかなと CJK の統合漢字。guest/insertmenu.golden の資源の名前)。
const QUESTION_RANGES: [(u16, u16); 2] = [(0x3040, 0x30FF), (0x4E00, 0x9FFF)];

/// 名前の ANSI のバイトを、既定の ANSI コードページから UTF-16 にする。
///
/// # 契約
/// - 拒む: 932 で CP932 として正しくない名前は `None`
/// - 後: 1252 はバイトごとの表の文字、932 は MultiByteToWideChar(932, MB_ERR_INVALID_CHARS) と同じ文字 @test(sake::guests insertmenu::the_default_host_matches_windows)
fn wide(bytes: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    match code_page {
        CodePage::Western => Some(bytes.iter().map(|&byte| western_unit(byte)).collect()),
        CodePage::Japanese => cp932::decode(bytes, Invalid::Fail).ok(),
    }
}

/// 項目の名前を既定の ANSI コードページのバイトにする。
///
/// # 契約
/// - 拒む: 1252 の表に無く [`QUESTION_RANGES`] にも無い文字、932 で最も近い文字にもできない文字は `None`
/// - 後: 1252 は表の文字、かな・漢字は `?`。932 は WideCharToMultiByte(932, 0) と同じバイト @test(sake::guests insertmenu::the_default_host_matches_windows)
fn narrow(text: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    match code_page {
        CodePage::Western => text
            .iter()
            .map(|&unit| western(unit).or_else(|| QUESTION_RANGES.iter().any(|&(low, high)| low <= unit && unit <= high).then_some(b'?')))
            .collect(),
        CodePage::Japanese => ansi(text, code_page),
    }
}

/// メニュー `menu` が、あるウィンドウのメニューの行そのものか。
///
/// # 契約
/// - 後: どれかのウィンドウのメニューのハンドルなら `true` @test(sake::guests insertmenu::the_default_host_matches_windows)
fn is_bar(ctx: &Ctx<'_, '_, User>, menu: u32) -> bool {
    ctx.dll().windows.values().any(|window| window.menu.as_ref().is_some_and(|placed| placed.handle == menu))
}

/// 差し込む位置を決めて項目を足す (InsertMenuA と InsertMenuItemA の共通の末尾)。
///
/// # 契約
/// - 拒む: 位置でないときの 16 ビットを超える番号、メニューの行そのものへの差し込みは `End`
/// - 後: 番号の項目の前 (無い番号なら渡したメニューの最後) か位置の前 (範囲の外なら最後) に項目を足して TRUE
/// - 変える: ctx
/// - 失敗: 何も変えない
fn insert_entry(ctx: &mut Ctx<'_, '_, User>, api: &'static str, menu: u32, item: u32, by_position: bool, entry: Item) -> Result<Reply, End> {
    let (owner, index) = if !by_position {
        let wanted = u16::try_from(item).map_err(|_| unsupported(api, User32Case::IndexOver16Bits))?;
        ctx.dll().menus.find_command(menu, wanted).ok().flatten().unwrap_or((menu, usize::MAX))
    } else {
        (menu, item as usize)
    };
    if is_bar(ctx, owner) {
        return Err(unsupported(api, User32Case::InsertIntoMenuBar));
    }
    ctx.dll_mut().menus.insert_item(owner, index, entry).ok_or(unsupported(api, User32Case::DestroyedMenu))?;
    Ok(Reply::Return(TRUE))
}

/// user32 の InsertMenuA: 項目を差し込む (古い形)。
///
/// # 契約
/// - 拒む: MF_GRAYED・MF_POPUP・MF_CHECKED・MF_SEPARATOR・MF_BYPOSITION の他の旗、16 ビットを超える番号、メニューでないハンドル、読めないか長すぎる名前、932 で CP932 として正しくない名前、メニューの行そのものへ差し込むこと、kome の失敗なら `End`
/// - 後: 番号の項目の前 (無い番号なら最後) か位置の前 (範囲の外なら最後) に項目を足して TRUE (最後のエラーは変えない)。NULL の名前は灰色の区切りの項目 (insertmenu.golden の im.items)。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる。メニューは変えない
fn insert_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, flags, id, name): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "InsertMenuA";
    const MF_GRAYED: u32 = 0x1;
    const MF_POPUP: u32 = 0x10;
    const MF_CHECKED: u32 = 0x8;
    const MF_SEPARATOR: u32 = 0x800;
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let known = MF_GRAYED | MF_POPUP | MF_CHECKED | MF_SEPARATOR | MF_BYPOSITION;
    if flags & !known != 0 {
        return Err(unsupported(API, User32Case::OtherMenuFlags));
    }
    let target = if flags & MF_POPUP != 0 {
        Target::Popup(id)
    } else {
        Target::Command(u16::try_from(id).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?)
    };
    // 実機は NULL の名前でも空の項目を入れて成功する (membad プローブの insmenu.nullname は 1)。
    let bytes = if name == 0 || flags & MF_SEPARATOR != 0 {
        Vec::new()
    } else {
        match abi::read_c_string(ctx.core().process, ctx.env(), Va::new(name), NAME_LIMIT).or_fault()? {
            Ok(Some(bytes)) => bytes,
            Ok(None) | Err(_) => return Err(unsupported(API, User32Case::UnreadableOrLongName)),
        }
    };
    let text = wide(&bytes, ctx.core().code_page).ok_or(unsupported(API, User32Case::NameInvalidCp932In932))?;
    // 実機は NULL の名前の項目を灰色の区切りにする (insertmenu.golden の im.items — 状態は 0x803)。
    let separator = flags & MF_SEPARATOR != 0 || name == 0;
    let entry = Item { checked: flags & MF_CHECKED != 0, separator, grayed: flags & MF_GRAYED != 0 || separator, target, text, measured: false };
    insert_entry(ctx, API, menu, item, flags & MF_BYPOSITION != 0, entry)
}

/// # 契約
/// - 拒む: 読めない MENUITEMINFOA、大きさの誤りとメニューでないハンドルの組、MIIM_ID | MIIM_TYPE の他の欄、MFT_STRING の他の種類、16 ビットを超える番号、NULL・読めない・長すぎる名前、932 で CP932 として正しくない名前、メニューの行そのものへ差し込むこと、kome の失敗なら `End`
/// - 後: 番号の項目の前 (無い番号なら渡したメニューの最後)、位置の前 (範囲の外なら最後) に、名前 (cch は見ない) と番号の項目を足して TRUE (最後のエラーは変えない)。cbSize が 44 と 48 でなければ ERROR_INVALID_PARAMETER、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる。メニューは変えない
fn insert_menu_item_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, by_position, info): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let _at = ctx.at();
    const API: &str = "InsertMenuItemA";
    let Ok([size, mask, kind, _, id, _, _, _, _, name, _]) = abi::read_value::<[u32; INFO_WORDS]>(ctx.core().process, ctx.env(), Va::new(info)).or_fault()? else {
        return Err(unsupported(API, User32Case::UnreadableMenuItemInfo));
    };
    if let Some(reply) = crate::win::user32::menu::state::refuse_size(ctx, API, menu, size)? {
        return Ok(reply);
    }
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    if mask != MIIM_ID_TYPE {
        return Err(unsupported(API, User32Case::OtherMenuItemMask));
    }
    if kind != MFT_STRING {
        return Err(unsupported(API, User32Case::OtherMenuType));
    }
    let id = u16::try_from(id).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
    if name == 0 {
        return Err(unsupported(API, User32Case::NullName));
    }
    let Ok(Some(bytes)) = abi::read_c_string(ctx.core().process, ctx.env(), Va::new(name), NAME_LIMIT).or_fault()? else { return Err(unsupported(API, User32Case::UnreadableOrLongName)) };
    let text = wide(&bytes, ctx.core().code_page).ok_or(unsupported(API, User32Case::NameInvalidCp932In932))?;
    let entry = Item { checked: false, separator: false, grayed: false, target: Target::Command(id), text, measured: false };
    insert_entry(ctx, API, menu, item, by_position != FALSE, entry)
}

/// # 契約
/// - 拒む: MF_BYCOMMAND と MF_BYPOSITION の他の旗、メニューでないハンドル、16 ビットを超える番号、NULL の入れ物と 0 でない大きさ、負の大きさ、[`narrow`] の拒む名前、kome の失敗なら `End`
/// - 後: 大きさ 0 なら何も書かずに名前の ANSI のバイトの数。他は大きさ - 1 バイトまでの名前と NUL を書いて書いたバイトの数 (最後のエラーは変えない)。無い番号と範囲の外の位置は入れ物の初めに NUL を書いて 0 と ERROR_MENU_ITEM_NOT_FOUND。書けなければ access violation @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
fn get_menu_string_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, out, size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "GetMenuStringA";
    let menus = &ctx.dll().menus;
    if menus.get(menu).is_none() {
        return Err(unsupported(API, User32Case::NotMenuHandle));
    }
    let size = usize::try_from(size.cast_signed()).map_err(|_| unsupported(API, User32Case::NegativeSize))?;
    if out == 0 && size != 0 {
        return Err(unsupported(API, User32Case::NullBufferNonzeroSize));
    }
    let found = match flags {
        MF_BYCOMMAND => {
            let id = u16::try_from(item).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
            menus.find_command(menu, id).ok().flatten()
        }
        MF_BYPOSITION => usize::try_from(item).ok().filter(|&index| menus.get(menu).is_some_and(|found| index < found.items.len())).map(|index| (menu, index)),
        _ => return Err(unsupported(API, User32Case::OtherMenuFlags)),
    };
    let Some(entry) = found.and_then(|(owner, index)| menus.get(owner).and_then(|owner| owner.items.get(index))) else {
        if out != 0
            && size != 0
            && let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &[0]).or_raise(at)?
        {
            return Ok(reply);
        }
        return ctx.fail(WinError::MENU_ITEM_NOT_FOUND, 0);
    };
    let text = narrow(&entry.text, ctx.core().code_page).ok_or(unsupported(API, User32Case::NameNotAnsi))?;
    if size == 0 {
        return Ok(Reply::Return(u32::try_from(text.len()).map_err(|_| unsupported(API, User32Case::NameTooLong))?));
    }
    let shown = text.get(..size.saturating_sub(1).min(text.len())).unwrap_or_default();
    let mut bytes = shown.to_vec();
    bytes.push(0);
    if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(u32::try_from(shown.len()).map_err(|_| unsupported(API, User32Case::NameTooLong))?))
}
