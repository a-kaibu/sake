//! メニューの資源 (RT_MENU) を読んでメニューを作る: LoadMenuA と、クラスのメニュー (CreateWindowExA)。

use super::{Item, Menu, Menus, Target};
use crate::end::End;
use crate::pe::Key;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::rescursor::{MenuName, resource_key, table_bytes};
use crate::win::Reply;

/// メニューの資源の種類 (RT_MENU)。
const RT_MENU: u16 = 4;
/// 資源の項目の印: 灰色の (選べない) 項目 (MF_GRAYED)。
const MF_GRAYED: u16 = 0x0001;
/// 資源の項目の印: 灰色に見えないが選べない項目 (MF_DISABLED。INACTIVE)。
const MF_DISABLED: u16 = 0x0002;
/// 資源の項目の印: 印をつけた項目 (MF_CHECKED)。
const MF_CHECKED: u16 = 0x0008;
/// 資源の項目の印: サブメニュー (MF_POPUP)。
const MF_POPUP: u16 = 0x0010;
/// 資源の項目の印: その段の最後の項目 (MF_END)。
const MF_END: u16 = 0x0080;
/// サブメニューの入れ子の最も深い段。
const DEPTH_LIMIT: usize = 8;

/// 資源を読む位置。
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// 16 ビットを一つ読む。
    ///
    /// # 契約
    /// - 拒む: 資源の終わりを越えれば `End`
    /// - 後: 次の 16 ビット (little endian) @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u16, End>)]
    fn word(&mut self) -> Result<u16, End> {
        let end = self.at.checked_add(2).ok_or(broken())?;
        let [low, high] = *self.bytes.get(self.at..end).and_then(|pair| <&[u8; 2]>::try_from(pair).ok()).ok_or(broken())?;
        self.at = end;
        Ok(u16::from_le_bytes([low, high]))
    }

    /// 0 で終わる UTF-16 の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 の前に資源が尽きれば `End`
    /// - 後: 終わりの 0 を除いた名前 @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 名前の途中で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<u16>, End>)]
    fn text(&mut self) -> Result<Vec<u16>, End> {
        let mut text = Vec::new();
        loop {
            match self.word()? {
                0 => return Ok(text),
                unit => text.push(unit),
            }
        }
    }
}

/// 壊れた資源。
///
/// # 契約
/// - 後: LoadMenuA の壊れたメニューの資源の `End` @test(sake::guests menu::the_default_host_matches_windows)
fn broken() -> End {
    unsupported("LoadMenuA", User32Case::BrokenMenuResource)
}

/// 資源の一つの段 (と入れ子のサブメニュー) を読み、メニューを作る。
///
/// # 契約
/// - 拒む: 壊れた資源、測っていない項目の印 (MF_GRAYED・MF_DISABLED・MF_CHECKED・MF_POPUP・MF_END の他)、印のある名前の空の項目、項目の無い段、[`DEPTH_LIMIT`] より深い入れ子、ハンドルが尽きれば `End`
/// - 後: 段の項目 (サブメニューは先に作ったハンドル) のメニューのハンドル。名前の空の項目は灰色で選べない項目にし、サブメニューでなければ区切りにする @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows)
/// - 変える: menus, reader.at
/// - 失敗: 変えうる menus, reader.at — 入れ子のサブメニューを作った後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Reader, &mut Menus, usize) -> Result<u32, End>)]
fn parse(reader: &mut Reader<'_>, menus: &mut Menus, depth: usize) -> Result<u32, End> {
    const API: &str = "LoadMenuA";
    if depth > DEPTH_LIMIT {
        return Err(unsupported(API, User32Case::SubmenusTooDeep));
    }
    let mut menu = Menu::default();
    loop {
        let flags = reader.word()?;
        if flags & !(MF_GRAYED | MF_DISABLED | MF_CHECKED | MF_POPUP | MF_END) != 0 {
            return Err(unsupported(API, User32Case::UnmeasuredItemMark));
        }
        let id = if flags & MF_POPUP == 0 { Some(reader.word()?) } else { None };
        let text = reader.text()?;
        // 名前の空の項目は灰色で選べない項目になり、サブメニューでなければ区切りになる (guest/menusep.golden)。
        let empty = text.is_empty();
        if empty && flags & (MF_GRAYED | MF_DISABLED | MF_CHECKED) != 0 {
            return Err(unsupported(API, User32Case::EmptyNameItemWithMark));
        }
        let target = match id {
            Some(id) if empty => Target::Separator(id),
            Some(id) => Target::Command(id),
            None => Target::Popup(parse(reader, menus, depth.saturating_add(1))?),
        };
        menu.items.push(Item { checked: flags & MF_CHECKED != 0, grayed: empty || flags & MF_GRAYED != 0, disabled: empty || flags & MF_DISABLED != 0, target, text, picture: false, data: 0, radio: false, measured: false });
        if flags & MF_END != 0 {
            break;
        }
    }
    menus.insert(menu).ok_or(unsupported(API, User32Case::MenuHandlesExhausted))
}

/// 資源のメニューを読む。
///
/// # 契約
/// - 拒む: [`resource_key`]・[`table_bytes`]・[`parse`] の拒むもの、拡張の形 (版か見出しの大きさが 0 でない) の資源なら `End`
/// - 後: モジュールが NULL なら実行ファイル。在るメニューは新しいメニュー (サブメニューも新しく作る) のハンドルを返し、最後のエラーは変えない。無いメニューは NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests menu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と内容を読むか、サブメニューを作るか、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn load_menu_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadMenuA";
    let (module, key) = match resource_key(ctx, API, args)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    match load_resource_menu(ctx, API, module, &key)? {
        Some(handle) => Ok(Reply::Return(handle)),
        None => ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0),
    }
}

/// モジュール `module` のメニューの資源 `key` から新しいメニューを作る (LoadMenuA とクラスのメニュー)。
///
/// # 契約
/// - 拒む: [`table_bytes`]・[`parse`] の拒むもの、拡張の形 (版か見出しの大きさが 0 でない) の資源なら `End`
/// - 後: 在れば新しいメニュー (サブメニューも新しく作る) のハンドル、無ければ `None` (最後のエラーは変えない) @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 内容を読むか、サブメニューを作る途中で止まる
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &Key) -> Result<Option<u32>, End>)]
pub(in crate::win::user32) fn load_resource_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, module: u32, key: &Key) -> Result<Option<u32>, End> {
    let (_, core, env) = ctx.parts();
    let Some(bytes) = table_bytes(core, env, api, module, RT_MENU, key)? else {
        return Ok(None);
    };
    let mut reader = Reader { bytes: &bytes, at: 0 };
    if reader.word()? != 0 || reader.word()? != 0 {
        return Err(unsupported(api, User32Case::ExtendedMenuResource));
    }
    parse(&mut reader, &mut ctx.dll_mut().menus, 0).map(Some)
}

/// クラス (モジュール `module`) のメニューの名前 `name` のメニューを作る (CreateWindowExA)。
///
/// # 契約
/// - 拒む: [`load_resource_menu`] の拒むもの、資源のディレクトリの無いモジュール、名前つきのメニューの資源のあるモジュールの ASCII でない名前 (綴りの比べ方を測っていない) なら `End`
/// - 後: 鍵の名前は [`load_resource_menu`] と同じ。ASCII でない名前は、名前つきのメニューの資源が無いのでどれとも一致せず `None` @test(sake::guests classmenu::the_default_host_matches_windows) @test(sake::guests classnomenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`load_resource_menu`] の失敗
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &MenuName) -> Result<Option<u32>, End>)]
pub(in crate::win::user32) fn load_class_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, module: u32, name: &MenuName) -> Result<Option<u32>, End> {
    match name {
        MenuName::Key(key) => load_resource_menu(ctx, api, module, key),
        MenuName::NonAscii(_) => {
            let Ok(Some(resources)) = ctx.core().resources_of(module) else {
                return Err(unsupported(api, User32Case::ModuleWithoutResources));
            };
            for (kind, entry) in resources.all().map(|(pair, _)| pair) {
                if *kind == Key::Id(RT_MENU) && matches!(entry, Key::Name(_)) {
                    return Err(unsupported(api, User32Case::NonAsciiMenuName));
                }
            }
            Ok(None)
        }
    }
}
