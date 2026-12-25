//! メニューの雛形を読んでメニューを作る: LoadMenuA・W (資源 RT_MENU)・LoadMenuIndirectA・W (メモリ) と、クラスのメニュー (CreateWindowExA)。
//!
//! Windows 実機 (guest/menuload.golden・menuodd.golden) で測った規則:
//! - 雛形の初めは版と、その後の 4 バイトから最初の項目までの距離の二語。版は 0 (古い形) と 1 (拡張の形) だけで、他の版は NULL (最後のエラーは
//!   変えない)。A と W は同じ (名前はどちらも UTF-16)。
//! - 古い形の項目は、旗 (種類・状態・MF_POPUP・MF_END)・番号 (サブメニューの項目には無く、番号はサブメニューのハンドル)・名前。
//! - 拡張の形の項目は (番地によらず雛形の初めから数えて) 4 バイトの境から、fType・fState・番号・印 (1: サブメニュー、0x80: 段の最後)・名前。サブメニューの項目は、名前の後の
//!   4 バイトの境に文脈の番号があり、その後にサブメニューの項目が続く。サブメニューの項目も自分の番号を持つ。
//! - 種類の 0x0004 は右寄せ (MFT_RIGHTJUSTIFY) と読む (guest/menuflag.golden)。持ち主が描く項目のデータは名前の番地で、古い形では名前が付かない。
//! - 名前の空の項目は名前の無い項目 (区切り) になる。

use super::item::{Fields, KINDS, Kind, Label, MFS_CHECKED, MFS_DISABLED, MFS_GRAYED, MFT_BITMAP, MFT_OWNERDRAW, MFT_RIGHTJUSTIFY, MFT_RIGHTORDER, ItemState};
use super::{Item, Menu, Menus};
use crate::end::End;
use crate::guest::{PAGE, Va};
use crate::pe::Key;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FirstUse, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::rescursor::{MenuName, resource_key, table_bytes, wide_resource_key};

/// 雛形からメニューを作る関数。
pub static APIS: [Api; 4] = [
    api!(User32, "LoadMenuA", load_menu_a, FirstUse::CALLED),
    api!(User32, "LoadMenuW", load_menu_w, FirstUse::CALLED),
    api!(User32, "LoadMenuIndirectA", load_menu_indirect_a, FirstUse::CALLED),
    api!(User32, "LoadMenuIndirectW", load_menu_indirect_w, FirstUse::CALLED),
];

/// メニューの資源の種類 (RT_MENU)。
const RT_MENU: u16 = 4;
/// 古い形の項目の印: サブメニュー (MF_POPUP)。
const MF_POPUP: u32 = 0x0010;
/// 項目の印: その段の最後の項目 (MF_END)。
const MF_END: u32 = 0x0080;
/// 拡張の形の項目の印: サブメニュー。
const HAS_SUBMENU: u32 = 0x0001;
/// サブメニューの入れ子の最も深い段。
const DEPTH_LIMIT: usize = 8;
/// メモリの雛形を読む最も大きいバイト数。
const TEMPLATE_LIMIT: usize = 0x1_0000;

/// 雛形の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// 古い形 (版 0)。
    Old,
    /// 拡張の形 (版 1)。
    Extended,
}

impl Form {
    /// 版 `version` の形。
    ///
    /// # 契約
    /// - 拒む: 0 と 1 の他の版は `None`
    /// - 後: 0 は古い形、1 は拡張の形 @kani(menu_template_words) @test(sake::guests menuload::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 版はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u16) -> Option<Form>)]
    const fn of(version: u16) -> Option<Form> {
        match version {
            0 => Some(Form::Old),
            1 => Some(Form::Extended),
            _ => None,
        }
    }
}

/// 雛形の項目の見出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Header {
    /// 種類。
    kind: Kind,
    /// 状態。
    state: ItemState,
    /// サブメニューの項目か。
    popup: bool,
    /// 段の最後の項目か。
    last: bool,
}

impl Header {
    /// この見出しと番号 `id`・名前 `text` (番地 `at`) の項目の欄。
    ///
    /// # 契約
    /// - 後: 渡したとおりの欄。持ち主が描く項目のデータは名前の番地 @test(sake::guests menuodd::the_default_host_matches_windows) @test(sake::guests menuload::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, Option<u32>, Option<Vec<u16>>, u32) -> Fields)]
    fn fields(self, id: Option<u32>, text: Option<Vec<u16>>, at: u32) -> Fields {
        let data = self.kind.has(MFT_OWNERDRAW).then_some(at);
        Fields { id, kind: Some(self.kind), state: Some(self.state), text: Some(Label::of(text)), data, ..Fields::default() }
    }
}

/// 古い形の項目の旗 `flags` の見出し。
///
/// # 契約
/// - 拒む: 種類・状態・MF_POPUP・MF_END の他のビットと、右から左へ並べる種類は `None`
/// - 後: 旗のとおりの見出し @kani(menu_template_words) @test(sake::guests menuload::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Option<Header>)]
fn old_header(flags: u32) -> Option<Header> {
    const STATES: u32 = MFS_GRAYED | MFS_DISABLED | MFS_CHECKED;
    if flags & !(KINDS | STATES | MF_POPUP | MF_END) != 0 {
        return None;
    }
    header(flags & KINDS, flags & STATES, flags & MF_POPUP != 0, flags & MF_END != 0)
}

/// 拡張の形の項目の種類 `kind`・状態 `state`・印 `info` の見出し。
///
/// # 契約
/// - 拒む: 知らない種類・状態・印のビットと、右から左へ並べる種類は `None`
/// - 後: 欄のとおりの見出し @kani(menu_template_words) @test(sake::guests menuload::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<Header>)]
fn extended_header(kind: u32, state: u32, info: u32) -> Option<Header> {
    if info & !(HAS_SUBMENU | MF_END) != 0 {
        return None;
    }
    header(kind, state, info & HAS_SUBMENU != 0, info & MF_END != 0)
}

/// 種類と状態のビットの見出し。
///
/// # 契約
/// - 拒む: 知らない種類と状態のビットと、右から左へ並べる種類は `None`
/// - 後: 渡したとおりの見出し。ビットマップの種類のビット (0x0004) は右寄せと読む @kani(menu_template_words) @test(sake::guests menuflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32, u32, bool, bool) -> Option<Header>)]
fn header(kind: u32, state: u32, popup: bool, last: bool) -> Option<Header> {
    let right = if kind & MFT_BITMAP == 0 { 0 } else { MFT_RIGHTJUSTIFY };
    let kind = Kind::of(kind & !MFT_BITMAP | right).filter(|kind| !kind.has(MFT_RIGHTORDER))?;
    Some(Header { kind, state: ItemState::of(state)?, popup, last })
}

/// 雛形を読む位置。
struct Reader<'a> {
    api: &'static str,
    /// 雛形のゲストの番地。
    base: u32,
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// 尽きた雛形。
    ///
    /// # 契約
    /// - 後: 呼んだ関数の壊れた雛形の `End` @test(a_cut_template_is_refused)
    fn broken(&self) -> End {
        unsupported(self.api, User32Case::BrokenMenuResource)
    }

    /// 16 ビットを一つ読む。
    ///
    /// # 契約
    /// - 拒む: 雛形の終わりを越えれば `End` @test(a_cut_template_is_refused)
    /// - 後: 次の 16 ビット (little endian) @test(sake::guests menu::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u16, End>)]
    fn word(&mut self) -> Result<u16, End> {
        let end = self.at.checked_add(2).ok_or(self.broken())?;
        let [low, high] = *self.bytes.get(self.at..end).and_then(|pair| <&[u8; 2]>::try_from(pair).ok()).ok_or(self.broken())?;
        self.at = end;
        Ok(u16::from_le_bytes([low, high]))
    }

    /// 32 ビットを一つ読む。
    ///
    /// # 契約
    /// - 拒む: 雛形の終わりを越えれば `End`
    /// - 後: 次の 32 ビット (little endian) @test(sake::guests menuload::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 前の半分だけ読んで止まる
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, End>)]
    fn long(&mut self) -> Result<u32, End> {
        let low = self.word()?;
        Ok(u32::from(low) | u32::from(self.word()?) << 16)
    }

    /// 0 で終わる UTF-16 の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 の前に雛形が尽きれば `End` @test(a_cut_template_is_refused)
    /// - 後: 終わりの 0 を除いた名前。空なら `None` @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 名前の途中で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Vec<u16>>, End>)]
    fn text(&mut self) -> Result<Option<Vec<u16>>, End> {
        let mut text = Vec::new();
        loop {
            match self.word()? {
                0 => return Ok(Some(text).filter(|text| !text.is_empty())),
                unit => text.push(unit),
            }
        }
    }

    /// 読む位置のゲストの番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに入らない位置なら `End`
    /// - 後: 雛形の番地に、読む位置を足したもの @test(sake::guests menuload::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<u32, End>)]
    fn here(&self) -> Result<u32, End> {
        let at = u32::try_from(self.at).map_err(|_| unsupported(self.api, User32Case::BrokenMenuResource))?;
        Ok(self.base.wrapping_add(at))
    }

    /// 次の 4 バイトの境へ進む。
    ///
    /// # 契約
    /// - 後: 位置は 4 の倍数で、前の位置より 4 以上は進まない @test(sake::guests menuload::the_default_host_matches_windows)
    /// - 変える: self.at
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self))]
    const fn align(&mut self) {
        self.at = self.at.saturating_add(3) & !3;
    }

    /// 項目の見出しと番号と名前を読む。
    ///
    /// # 契約
    /// - 拒む: 尽きた雛形と、[`old_header`]・[`extended_header`] の拒む項目なら `End`
    /// - 後: 見出しと、項目の番号 (古い形のサブメニューの項目は `None`)・名前・種類・状態・データの欄。拡張の形のサブメニューの項目は、文脈の番号も読み飛ばす @test(sake::guests menuload::the_default_host_matches_windows)
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 項目の途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Self, Form) -> Result<(Header, Fields), End>)]
    fn item(&mut self, form: Form) -> Result<(Header, Fields), End> {
        let refused = unsupported(self.api, User32Case::UnmeasuredItemMark);
        match form {
            Form::Old => {
                let header = old_header(u32::from(self.word()?)).ok_or(refused)?;
                let id = if header.popup { None } else { Some(u32::from(self.word()?)) };
                let at = self.here()?;
                let text = self.text()?.filter(|_| !header.kind.has(MFT_OWNERDRAW));
                Ok((header, header.fields(id, text, at)))
            }
            Form::Extended => {
                self.align();
                let (kind, state, id) = (self.long()?, self.long()?, self.long()?);
                let header = extended_header(kind, state, u32::from(self.word()?)).ok_or(refused)?;
                let at = self.here()?;
                let text = self.text()?;
                if header.popup {
                    self.align();
                    self.long()?;
                }
                Ok((header, header.fields(Some(id), text, at)))
            }
        }
    }
}

/// 雛形の一つの段 (と入れ子のサブメニュー) を読み、メニューを作る。
///
/// # 契約
/// - 拒む: [`Reader::item`] の拒むもの、[`DEPTH_LIMIT`] より深い入れ子、ハンドルが尽きれば `End`
/// - 後: 段の項目 (サブメニューは先に作ったハンドル) のメニューのハンドル @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows) @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: menus, reader.at
/// - 失敗: 変えうる menus, reader.at — 入れ子のサブメニューを作った後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Reader, &mut Menus, Form, usize) -> Result<u32, End>)]
fn parse(reader: &mut Reader<'_>, menus: &mut Menus, form: Form, depth: usize) -> Result<u32, End> {
    if depth > DEPTH_LIMIT {
        return Err(unsupported(reader.api, User32Case::SubmenusTooDeep));
    }
    let mut menu = Menu::default();
    loop {
        let (header, fields) = reader.item(form)?;
        let sub = if header.popup { Some(parse(reader, menus, form, depth.saturating_add(1))?) } else { None };
        menu.items.push(Item::new(Fields { id: fields.id.or(sub), sub: Some(sub.unwrap_or(0)), ..fields }));
        if header.last {
            break;
        }
    }
    menus.insert(menu).map(core::num::NonZeroU32::get).ok_or(unsupported(reader.api, User32Case::MenuHandlesExhausted))
}

/// 番地 `base` の雛形 `bytes` から新しいメニューを作る。
///
/// # 契約
/// - 拒む: 尽きた雛形と [`parse`] の拒むものなら `End` @test(a_cut_template_is_refused)
/// - 後: 新しいメニュー (サブメニューも新しく作る) のハンドル。知らない版なら `None` @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: menus
/// - 失敗: 変えうる menus — サブメニューを作った後で止まる
///
/// 篩型で絞らない: 雛形はどのバイトでも (境を確かめて読む)
#[flux_rs::spec(fn(&mut Menus, &str, u32, &[u8]) -> Result<Option<u32>, End>)]
fn build(menus: &mut Menus, api: &'static str, base: u32, bytes: &[u8]) -> Result<Option<u32>, End> {
    let mut reader = Reader { api, base, bytes, at: 0 };
    let (version, skip) = (reader.word()?, reader.word()?);
    let Some(form) = Form::of(version) else { return Ok(None) };
    reader.at = reader.at.saturating_add(usize::from(skip));
    parse(&mut reader, menus, form, 0).map(Some)
}

/// # 契約
/// - 拒む: [`resource_key`] と [`load`] の拒むものなら `End`
/// - 後: 名前を ANSI で読む [`load`] @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か、[`load`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn load_menu_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadMenuA";
    match resource_key(ctx, API, args)? {
        Ok((module, key)) => load(ctx, API, module, &key),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`wide_resource_key`] と [`load`] の拒むものなら `End`
/// - 後: 名前を UTF-16 で読む [`load`] @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か、[`load`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn load_menu_w(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "LoadMenuW";
    match wide_resource_key(ctx, API, args)? {
        Ok((module, key)) => load(ctx, API, module, &key),
        Err(reply) => Ok(reply),
    }
}

/// 資源のメニューを読む。
///
/// # 契約
/// - 拒む: [`load_resource_menu`] の拒むものなら `End`
/// - 後: 在るメニューは新しいメニュー (サブメニューも新しく作る) のハンドルを返し、最後のエラーは変えない。無いメニューは NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 内容を読むか、サブメニューを作るか、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &Key) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, User>, api: &'static str, module: u32, key: &Key) -> Result<Reply, End> {
    match load_resource_menu(ctx, api, module, key)? {
        Some(handle) => Ok(Reply::Return(handle)),
        None => ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0),
    }
}

/// # 契約
/// - 拒む: [`indirect`] の拒むもの
/// - 後: [`indirect`] と同じ @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`indirect`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn load_menu_indirect_a(ctx: &mut Ctx<'_, '_, User>, (template,): (u32,)) -> Result<Reply, End> {
    indirect(ctx, "LoadMenuIndirectA", template)
}

/// # 契約
/// - 拒む: [`indirect`] の拒むもの
/// - 後: [`indirect`] と同じ @test(sake::guests menuload::the_default_host_matches_windows) @test(sake::guests menuodd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`indirect`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn load_menu_indirect_w(ctx: &mut Ctx<'_, '_, User>, (template,): (u32,)) -> Result<Reply, End> {
    indirect(ctx, "LoadMenuIndirectW", template)
}

/// メモリの雛形 `template` からメニューを作る。
///
/// # 契約
/// - 拒む: 読めない雛形、[`build`] の拒むもの、kome の失敗なら `End`
/// - 後: [`build`] のメニュー。知らない版なら NULL (最後のエラーは変えない) @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 雛形を読むか、サブメニューを作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Reply, End>)]
fn indirect(ctx: &mut Ctx<'_, '_, User>, api: &'static str, template: u32) -> Result<Reply, End> {
    let bytes = readable(ctx, template)?;
    let made = build(&mut ctx.dll_mut().menus, api, template, &bytes)?;
    Ok(Reply::Return(made.unwrap_or(0)))
}

/// `at` から続けて読めるバイト (多くても [`TEMPLATE_LIMIT`])。雛形の大きさは中身を読むまで分からないので、ページごとに読めるだけ読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めない番地か限りまでのバイト @test(sake::guests menuload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Vec<u8>, End>)]
fn readable(ctx: &mut Ctx<'_, '_, User>, at: u32) -> Result<Vec<u8>, End> {
    let process = ctx.core().process;
    let mut bytes = Vec::new();
    let mut next = at;
    while bytes.len() < TEMPLATE_LIMIT {
        let mut page = vec![0u8; crate::guest::host_len(PAGE.saturating_sub(next % PAGE))];
        if abi::read_into(process, ctx.env(), Va::new(next), &mut page).or_fault()?.is_err() {
            break;
        }
        let Some(after) = u32::try_from(page.len()).ok().and_then(|len| next.checked_add(len)) else { break };
        bytes.append(&mut page);
        next = after;
    }
    Ok(bytes)
}

/// モジュール `module` のメニューの資源 `key` から新しいメニューを作る (LoadMenuA とクラスのメニュー)。
///
/// # 契約
/// - 拒む: [`table_bytes`]・[`build`] の拒むもの、知らない版の資源なら `End`
/// - 後: 在れば新しいメニュー (サブメニューも新しく作る) のハンドル、無ければ `None` (最後のエラーは変えない) @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 内容を読むか、サブメニューを作る途中で止まる
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &Key) -> Result<Option<u32>, End>)]
pub(in crate::win::user32) fn load_resource_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, module: u32, key: &Key) -> Result<Option<u32>, End> {
    let (_, core, env) = ctx.parts();
    let Some((base, bytes)) = table_bytes(core, env, api, module, RT_MENU, key)? else {
        return Ok(None);
    };
    build(&mut ctx.dll_mut().menus, api, base, &bytes)?.map(Some).ok_or(unsupported(api, User32Case::UnknownMenuVersion))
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

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
