//! メニューに項目を差し込む InsertMenuItemA と、項目の名前を読む GetMenuStringA (NScripter の体験版は
//! EnumFontFamiliesExA の呼び戻しで、フォントの名前の項目を「フォント」のポップアップの「デフォルト」の前に足す)。
//!
//! Windows 実機 (guest/insertmenu.golden、1252 の画面) で測った規則:
//! - InsertMenuItemA(MIIM_ID | MIIM_TYPE、MFT_STRING) は番号 (MF_BYCOMMAND) なら、その項目 ([`crate::win::user32::menu::Menus::find_command`]
//!   の順で最初のもの、ポップアップの中も) の前に、無い番号なら渡したメニューの最後に足す。位置なら、その位置の前に、
//!   項目の数以上の位置 (-1 も) なら最後に足す。名前は最初の NUL まで (cch は見ない。短くても 0 でも名前の全て)。
//!   TRUE を返し、最後のエラーは変えず、メニューのあるウィンドウの手続きへメッセージを送らない。cbSize が 44 と 48 でなければ
//!   FALSE と ERROR_INVALID_PARAMETER、メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE。
//! - MIIM_ID | MIIM_TYPE | MIIM_DATA も同じ名前の項目を足し、項目のデータを覚える。MIIM_TYPE と MFT_SEPARATOR は灰色で選べない
//!   番号 0 の区切り (GetMenuState 0x803) を足す。システムメニューにも足せる (guest/sysmenuthick.golden、113f の体験版)。
//! - 全ての欄 (0x3F。VCL の TMenuItem の形) は、番号・データ・状態 (灰色・選べない・印)・ラジオの印の種類・サブメニューの項目を足す。
//!   サブメニューの項目にも番号が残り、MF_BYCOMMAND で見つかる。区切りの名前は捨て、番号は残る (guest/formmenu.golden)。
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
    api!(User32, "InsertMenuItemA", insert_menu_item_a),
    api!(User32, "AppendMenuA", append_menu_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetMenuStringA", get_menu_string_a, crate::win::api::FirstUse::CALLED),
];

/// 番号で項目を探す旗 (MF_BYCOMMAND)。
const MF_BYCOMMAND: u32 = 0x0000;
/// 位置で項目を探す旗 (MF_BYPOSITION)。
const MF_BYPOSITION: u32 = 0x0400;
/// MENUITEMINFOA の fMask の MIIM_ID | MIIM_TYPE (NScripter の形)。
const MIIM_ID_TYPE: u32 = 0x0002 | 0x0010;
/// MENUITEMINFOA の fMask の MIIM_ID | MIIM_TYPE | MIIM_DATA (113f の体験版の形)。
const MIIM_ID_TYPE_DATA: u32 = MIIM_ID_TYPE | 0x0020;
/// MENUITEMINFOA の fMask の MIIM_TYPE だけ (113f の体験版の区切り)。
pub(super) const MIIM_TYPE: u32 = 0x0010;
/// MENUITEMINFOA の fMask の MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_CHECKMARKS | MIIM_TYPE | MIIM_DATA (VCL の TMenuItem の形)。
const MIIM_ALL: u32 = 0x003F;
/// MENUITEMINFOA の fType の MFT_RADIOCHECK。
const MFT_RADIOCHECK: u32 = 0x0200;
/// MENUITEMINFOA の fType の MFT_STRING。
pub(super) const MFT_STRING: u32 = 0;
/// MENUITEMINFOA の fType の MFT_SEPARATOR。
const MFT_SEPARATOR: u32 = 0x0800;
/// MENUITEMINFOA の読む語 (cbSize から cch まで)。
pub(super) const INFO_WORDS: usize = 11;
/// 名前を読む最大のバイトの数。
const NAME_LIMIT: usize = 4096;
/// 1252 の画面で `?` になると測った文字の範囲 (ひらがな・かたかなと CJK の統合漢字。guest/insertmenu.golden の資源の名前)。
const QUESTION_RANGES: [(u16, u16); 2] = [(0x3040, 0x30FF), (0x4E00, 0x9FFF)];

/// 名前の ANSI のバイトを、既定の ANSI コードページから UTF-16 にする。
///
/// # 契約
/// - 拒む: 932 で CP932 として正しくない名前は `None`
/// - 後: 1252 はバイトごとの表の文字、932 は MultiByteToWideChar(932, MB_ERR_INVALID_CHARS) と同じ文字 @test(sake::guests insertmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> Option<Vec<u16>>)]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16], CodePage) -> Option<Vec<u8>>)]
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
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> bool)]
pub(in crate::win::user32) fn is_bar(ctx: &Ctx<'_, '_, User>, menu: u32) -> bool {
    ctx.dll().windows.values().any(|window| window.menu.as_ref().is_some_and(|placed| placed.handle == menu))
}

/// InsertMenuItemA の足す項目の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Shape {
    /// 名前と番号の項目 (MIIM_ID | MIIM_TYPE)。MIIM_DATA もあれば項目のデータ。
    Text {
        /// 項目のデータ (MIIM_DATA が無ければ 0)。
        data: u32,
    },
    /// 区切り (MIIM_TYPE と MFT_SEPARATOR。番号は 0)。
    Separator,
    /// 全ての欄 ([`MIIM_ALL`]) の、名前と番号とデータの項目 (サブメニューがあってもよい)。
    Full(Marks),
    /// 全ての欄 ([`MIIM_ALL`]) の区切り。番号とデータは残り、名前は捨てる。
    FullSeparator,
}

/// 全ての欄で足す項目の印 (fState と、fType の MFT_RADIOCHECK)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Marks {
    /// 印 (MFS_CHECKED)。
    pub checked: bool,
    /// 灰色 (MF_GRAYED)。
    pub grayed: bool,
    /// 選べない (MF_DISABLED)。
    pub disabled: bool,
    /// ラジオの印の種類 (MFT_RADIOCHECK)。
    pub radio: bool,
}

/// 全ての欄 ([`MIIM_ALL`]) の MENUITEMINFOA の、fType `kind`・fState `state`・サブメニューの有無 `popup` の足す項目の形。
///
/// # 契約
/// - 拒む: MFT_STRING・MFT_RADIOCHECK・MFT_SEPARATOR の他の種類、0・1・2・3・8 の他の状態、状態かサブメニューのある区切りは `Err` (測っていない) @kani(user_full_menu_item_shape)
/// - 後: 状態の印の名前の項目か、区切り (guest/formmenu.golden) @test(sake::guests formmenu::the_default_host_matches_windows) @kani(user_full_menu_item_shape)
///
/// 篩型で絞らない: 種類と状態はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool) -> Result<Shape, User32Case>)]
pub(in crate::win::user32) const fn full_shape(kind: u32, state: u32, popup: bool) -> Result<Shape, User32Case> {
    let radio = match kind {
        MFT_STRING => false,
        MFT_RADIOCHECK => true,
        MFT_SEPARATOR if state == 0 && !popup => return Ok(Shape::FullSeparator),
        MFT_SEPARATOR => return Err(User32Case::OtherMenuState),
        _ => return Err(User32Case::OtherMenuType),
    };
    match state {
        0..=3 | 8 => Ok(Shape::Full(Marks { checked: state & 8 != 0, grayed: state & 1 != 0, disabled: state & 2 != 0, radio })),
        _ => Err(User32Case::OtherMenuState),
    }
}

/// MENUITEMINFOA の fMask `mask`・fType `kind`・dwItemData `data` の足す項目の形。
///
/// # 契約
/// - 拒む: MIIM_ID | MIIM_TYPE (と MIIM_DATA) の MFT_STRING、MIIM_TYPE の MFT_SEPARATOR の他は `Err` (測っていない欄か種類)
/// - 後: 名前の項目 (MIIM_DATA があればそのデータ、無ければ 0) か区切り (guest/insertmenu.golden・guest/sysmenuthick.golden) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @kani(user_insert_menu_item_shape)
///
/// 篩型で絞らない: 欄と種類はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Result<Shape, User32Case>)]
pub(in crate::win::user32) const fn info_shape(mask: u32, kind: u32, data: u32) -> Result<Shape, User32Case> {
    match (mask, kind) {
        (MIIM_ID_TYPE, MFT_STRING) => Ok(Shape::Text { data: 0 }),
        (MIIM_ID_TYPE_DATA, MFT_STRING) => Ok(Shape::Text { data }),
        (MIIM_TYPE, MFT_SEPARATOR) => Ok(Shape::Separator),
        (MIIM_ID_TYPE | MIIM_ID_TYPE_DATA | MIIM_TYPE, _) => Err(User32Case::OtherMenuType),
        _ => Err(User32Case::OtherMenuItemMask),
    }
}

/// # 契約
/// - 拒む: 読めない MENUITEMINFOA、大きさの誤りとメニューでないハンドルの組、[`info_shape`] と [`full_shape`] の拒む欄・種類・状態、印のビットマップ、メニューでないサブメニュー、足す先を中に持つサブメニュー、16 ビットを超える番号、NULL・読めない・長すぎる名前、932 で CP932 として正しくない名前、kome の失敗なら `End`
/// - 後: 番号の項目の前 (無い番号なら渡したメニューの最後)、位置の前 (範囲の外なら最後) に、名前 (cch は見ない) と番号 (と MIIM_DATA のデータ) の項目か、灰色で選べない番号 0 の区切りか、全ての欄 ([`MIIM_ALL`]) の [`full_shape`] の項目を足して TRUE (最後のエラーは変えない)。cbSize が 44 と 48 でなければ ERROR_INVALID_PARAMETER、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests insertmenu::the_default_host_matches_windows) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests formmenu::the_default_host_matches_windows) @test(sake::guests formbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn insert_menu_item_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, by_position, info): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "InsertMenuItemA";
    let Ok([size, mask, kind, state, id, submenu, checked, unchecked, data, name, _]) = abi::read_value::<[u32; INFO_WORDS]>(ctx.core().process, ctx.env(), Va::new(info)).or_fault()? else {
        return Err(unsupported(API, User32Case::UnreadableMenuItemInfo));
    };
    if let Some(reply) = crate::win::user32::menu::state::refuse_size(ctx, API, menu, size)? {
        return Ok(reply);
    }
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let shape = if mask == MIIM_ALL {
        if (checked, unchecked) != (0, 0) {
            return Err(unsupported(API, User32Case::MenuMarkBitmaps));
        }
        if submenu != 0 && ctx.dll().menus.get(submenu).is_none() {
            return Err(unsupported(API, User32Case::AppendedPopupNotMenu));
        }
        full_shape(kind, state, submenu != 0)
    } else {
        info_shape(mask, kind, data)
    }
    .map_err(|case| unsupported(API, case))?;
    let (owner, index) = if by_position == FALSE {
        let wanted = u16::try_from(item).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
        ctx.dll().menus.find_command(menu, wanted).ok().flatten().unwrap_or((menu, usize::MAX))
    } else {
        (menu, usize::try_from(item).unwrap_or(usize::MAX))
    };
    let entry = match shape {
        Shape::Text { data } => {
            let id = u16::try_from(id).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
            let text = item_name(ctx, API, name)?;
            Item { checked: false, grayed: false, disabled: false, target: Target::Command(id), text, picture: false, data, radio: false, measured: false }
        }
        Shape::Full(marks) => {
            let number = u16::try_from(id).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
            let target = if submenu == 0 { Target::Command(number) } else { Target::Linked { id: number, sub: submenu, separator: false } };
            let text = item_name(ctx, API, name)?;
            Item { checked: marks.checked, grayed: marks.grayed, disabled: marks.disabled, target, text, picture: false, data, radio: marks.radio, measured: false }
        }
        Shape::FullSeparator => {
            let number = u16::try_from(id).map_err(|_| unsupported(API, User32Case::IndexOver16Bits))?;
            Item { checked: false, grayed: true, disabled: true, target: Target::Separator(number), text: Vec::new(), picture: false, data, radio: false, measured: false }
        }
        Shape::Separator => Item { checked: false, grayed: true, disabled: true, target: Target::Separator(0), text: Vec::new(), picture: false, data: 0, radio: false, measured: false },
    };
    ctx.dll_mut().menus.insert_item(owner, index, entry).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: MF_BYCOMMAND と MF_BYPOSITION の他の旗、メニューでないハンドル、16 ビットを超える番号、NULL の入れ物と 0 でない大きさ、負の大きさ、[`narrow`] の拒む名前、kome の失敗なら `End`
/// - 後: 大きさ 0 なら何も書かずに名前の ANSI のバイトの数。他は大きさ - 1 バイトまでの名前と NUL を書いて書いたバイトの数 (最後のエラーは変えない)。無い番号と範囲の外の位置は入れ物の初めに NUL を書いて 0 と ERROR_MENU_ITEM_NOT_FOUND。書けなければ access violation @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_menu_string_a(ctx: &mut Ctx<'_, '_, User>, (menu, item, out, size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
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
            && let Err(reply) = ctx.write_or_raise(Va::new(out), &[0])?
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
    if let Err(reply) = ctx.write_or_raise(Va::new(out), &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(u32::try_from(shown.len()).map_err(|_| unsupported(API, User32Case::NameTooLong))?))
}

/// 項目の名前 (ゲストの ANSI の 0 で終わる文字列) を UTF-16 にする。
///
/// # 契約
/// - 拒む: NULL・読めない・長すぎる名前、932 で CP932 として正しくない名前、kome の失敗なら `End`
/// - 後: 既定の ANSI コードページで読んだ名前 @test(sake::guests insertmenu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Vec<u16>, End>)]
pub(super) fn item_name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, name: u32) -> Result<Vec<u16>, End> {
    if name == 0 {
        return Err(unsupported(api, User32Case::NullName));
    }
    let Ok(Some(bytes)) = abi::read_c_string(ctx.core().process, ctx.env(), Va::new(name), NAME_LIMIT).or_fault()? else { return Err(unsupported(api, User32Case::UnreadableOrLongName)) };
    wide(&bytes, ctx.core().code_page).ok_or(unsupported(api, User32Case::NameInvalidCp932In932))
}

/// AppendMenuA の旗: 名前の項目の印 (MF_GRAYED・MF_CHECKED)、区切り (MF_SEPARATOR)、サブメニュー (MF_POPUP)。
const APPEND_MARKS: u32 = 0x0001 | 0x0008;
const APPEND_SEPARATOR: u32 = 0x0800;
const APPEND_POPUP: u32 = 0x0010;

/// AppendMenuA が足す項目の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Appended {
    /// 名前と番号の項目 (印は旗のとおり)。
    Text { grayed: bool, checked: bool },
    /// 灰色で選べない区切り。
    Separator,
    /// サブメニュー (番号の欄がハンドル)。
    Popup,
    /// 測っていない旗。
    Unmeasured,
}

/// AppendMenuA の旗 `flags` が足す項目。Windows 実機 (guest/menusep.golden) は MF_STRING (0) と MF_GRAYED | MF_CHECKED の
/// 名前の項目、MF_SEPARATOR の区切り (灰色で選べない項目になる)、MF_POPUP のサブメニューを足す。
///
/// # 契約
/// - 後: MF_GRAYED と MF_CHECKED だけなら名前の項目、MF_SEPARATOR だけなら区切り、MF_POPUP だけならサブメニュー、他は測っていない @kani(append_menu_kinds)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::sig(fn(u32) -> Appended)]
const fn appended(flags: u32) -> Appended {
    match flags {
        APPEND_SEPARATOR => Appended::Separator,
        APPEND_POPUP => Appended::Popup,
        marks if marks & !APPEND_MARKS == 0 => Appended::Text { grayed: marks & 0x0001 != 0, checked: marks & 0x0008 != 0 },
        _ => Appended::Unmeasured,
    }
}

/// 名前の番地 `name` を合わせた項目の種類。印の無い名前の項目の NULL の名前は区切りになる (Windows 実機 guest/menuedit.golden の
/// insert.null.name: 状態 0x803 で番号は残る)。
///
/// # 契約
/// - 後: 印の無い `Text` で `name` が 0 なら区切り、他は `kind` のまま @kani(null_names_become_separators) @test(sake::guests menuedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(Appended, u32) -> Appended)]
const fn named(kind: Appended, name: u32) -> Appended {
    match (kind, name) {
        (Appended::Text { grayed: false, checked: false }, 0) => Appended::Separator,
        (kind, _) => kind,
    }
}

/// AppendMenuA・InsertMenuA・ModifyMenuA の旗 `flags` (MF_BYPOSITION を除いたもの)・番号の欄 `id`・名前 `name` が作る項目。
///
/// # 契約
/// - 拒む: 測っていない旗、16 ビットを超える番号、メニューでないサブメニュー、印のある項目かサブメニューの NULL の名前、サブメニューの空の名前、読めない・長すぎる名前、932 で CP932 として正しくない名前、kome の失敗なら `End`
/// - 後: [`appended`] と [`named`] の項目 (名前と番号、灰色で選べない区切りと番号、サブメニュー) @test(sake::guests menusep::the_default_host_matches_windows) @test(sake::guests menuedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, u32, u32) -> Result<Item, End>)]
pub(in crate::win::user32) fn new_item(ctx: &mut Ctx<'_, '_, User>, api: &'static str, flags: u32, id: u32, name: u32) -> Result<Item, End> {
    let kind = named(appended(flags), name);
    let text = match kind {
        Appended::Separator => Vec::new(),
        Appended::Unmeasured => return Err(unsupported(api, User32Case::OtherMenuType)),
        Appended::Text { .. } => item_name(ctx, api, name)?,
        Appended::Popup => {
            let text = item_name(ctx, api, name)?;
            if text.is_empty() {
                return Err(unsupported(api, User32Case::EmptyAppendedName));
            }
            text
        }
    };
    let number = || u16::try_from(id).map_err(|_| unsupported(api, User32Case::IndexOver16Bits));
    Ok(match kind {
        Appended::Text { grayed, checked } => Item { checked, grayed, disabled: false, target: Target::Command(number()?), text, picture: false, data: 0, radio: false, measured: false },
        Appended::Separator => Item { checked: false, grayed: true, disabled: true, target: Target::Separator(number()?), text, picture: false, data: 0, radio: false, measured: false },
        Appended::Popup if ctx.dll().menus.get(id).is_some() => Item { checked: false, grayed: false, disabled: false, target: Target::Popup(id), text, picture: false, data: 0, radio: false, measured: false },
        Appended::Popup => return Err(unsupported(api, User32Case::AppendedPopupNotMenu)),
        Appended::Unmeasured => return Err(unsupported(api, User32Case::OtherMenuType)),
    })
}

/// # 契約
/// - 拒む: 測っていない旗、16 ビットを超える番号、メニューでないサブメニュー、印のある項目かサブメニューの NULL の名前、サブメニューの空の名前、読めない・長すぎる名前、932 で CP932 として正しくない名前、ウィンドウのメニューの行へ足すこと、kome の失敗なら `End`
/// - 後: [`appended`] の項目 (名前と番号、灰色で選べない区切りと番号、サブメニュー) をメニューの最後に足して TRUE (最後のエラーは変えない)。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる。メニューは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn append_menu_a(ctx: &mut Ctx<'_, '_, User>, (menu, flags, id, name): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "AppendMenuA";
    if ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    if is_bar(ctx, menu) {
        return Err(unsupported(API, User32Case::InsertIntoMenuBar));
    }
    let entry = new_item(ctx, API, flags, id, name)?;
    ctx.dll_mut().menus.insert_item(menu, usize::MAX, entry).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
