//! メニューの雛形 (資源 RT_MENU と LoadMenuIndirect のメモリ) を読んでメニューを作る。
//!
//! Windows 実機 (guest/menuload.golden・menuodd.golden) で測った規則:
//! - 雛形の初めは版と、その後の 4 バイトから最初の項目までの距離の二語。版は 0 (古い形) と 1 (拡張の形) だけで、他の版は NULL (最後のエラーは
//!   変えない)。A と W は同じ (名前はどちらも UTF-16)。
//! - 古い形の項目は、旗 (種類・状態・MF_POPUP・MF_END)・番号 (サブメニューの項目には無く、番号はサブメニューのハンドル)・名前。
//! - 拡張の形の項目は (番地によらず雛形の初めから数えて) 4 バイトの境から、fType・fState・番号・印 (1: サブメニュー、0x80: 段の最後)・名前。サブメニューの項目は、名前の後の
//!   4 バイトの境に文脈の番号があり、その後にサブメニューの項目が続く。サブメニューの項目も自分の番号を持つ。
//! - 種類の 0x0004 は右寄せ (MFT_RIGHTJUSTIFY) と読む (guest/menuflag.golden)。持ち主が描く項目のデータは名前の番地で、古い形では名前が付かない。
//! - 名前の空の項目は名前の無い項目 (区切り) になる。

use super::item::{Fields, Item, ItemState, KINDS, Kind, Label, MFS_CHECKED, MFS_DISABLED, MFS_GRAYED, MFT_OWNERDRAW, MFT_RIGHTORDER};
use super::{Menu, Menus};
use crate::cases::User32Case;
use crate::menutemplate::{Marks, Masks, Old, aligned, extended, justified, old, skipped};
use crate::paging::{Within, address};
use sake_num::{Absent, OrAbsent};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

/// サブメニューの入れ子の最も深い段。
const DEPTH_LIMIT: usize = 8;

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
fn old_header(flags: u32) -> Option<Header> {
    const STATES: u32 = MFS_GRAYED | MFS_DISABLED | MFS_CHECKED;
    let Old { kind, state, marks } = old(flags, Masks { kinds: KINDS, states: STATES })?;
    header(kind, state, marks)
}

/// 拡張の形の項目の種類 `kind`・状態 `state`・印 `info` の見出し。
///
/// # 契約
/// - 拒む: 知らない種類・状態・印のビットと、右から左へ並べる種類は `None`
/// - 後: 欄のとおりの見出し @kani(menu_template_words) @test(sake::guests menuload::the_default_host_matches_windows)
fn extended_header(kind: u32, state: u32, info: u32) -> Option<Header> {
    header(kind, state, extended(info)?)
}

/// 種類と状態のビットの見出し。
///
/// # 契約
/// - 拒む: 知らない種類と状態のビットと、右から左へ並べる種類は `None`
/// - 後: 渡したとおりの見出し。ビットマップの種類のビット (0x0004) は右寄せと読む @kani(menu_template_words) @test(sake::guests menuflag::the_default_host_matches_windows)
fn header(kind: u32, state: u32, Marks { popup, last }: Marks) -> Option<Header> {
    let kind = Kind::of(justified(kind)).filter(|kind| !kind.has(MFT_RIGHTORDER))?;
    Some(Header { kind, state: ItemState::of(state)?, popup, last })
}

/// 雛形を読む位置。
struct Reader<'a> {
    /// 雛形のゲストの番地。
    base: u32,
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// 16 ビットを一つ読む。
    ///
    /// # 契約
    /// - 拒む: 雛形の終わりを越えれば壊れた雛形 @test(a_cut_template_is_refused)
    /// - 後: 次の 16 ビット (little endian) @test(sake::guests menu::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Result<u16, User32Case>)]
    fn word(&mut self) -> Result<u16, User32Case> {
        let end = self.at.checked_add(2).ok_or(User32Case::BrokenMenuResource)?;
        let [low, high] = *self.bytes.get(self.at..end).and_then(|pair| <&[u8; 2]>::try_from(pair).ok()).ok_or(User32Case::BrokenMenuResource)?;
        self.at = end;
        Ok(u16::from_le_bytes([low, high]))
    }

    /// 32 ビットを一つ読む。
    ///
    /// # 契約
    /// - 拒む: 雛形の終わりを越えれば壊れた雛形
    /// - 後: 次の 32 ビット (little endian) @test(sake::guests menuload::the_default_host_matches_windows)
    /// - 失敗: 変えうる self.at — 前の半分だけ読んで止まる
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, User32Case>)]
    fn long(&mut self) -> Result<u32, User32Case> {
        let low = self.word()?;
        let ([a, b], [c, d]) = (low.to_le_bytes(), self.word()?.to_le_bytes());
        Ok(u32::from_le_bytes([a, b, c, d]))
    }

    /// 0 で終わる UTF-16 の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 の前に雛形が尽きれば 誤り @test(a_cut_template_is_refused)
    /// - 後: 終わりの 0 を除いた名前。空なら `None` @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Vec<u16>>, User32Case>)]
    fn text(&mut self) -> Result<Option<Vec<u16>>, User32Case> {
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
    /// - 拒む: 32 ビットに入らない位置なら 誤り
    /// - 後: 雛形の番地に、読む位置を足したもの @test(sake::guests menuload::the_default_host_matches_windows)
    fn here(&self) -> Result<u32, User32Case> {
        let at = u32::try_from(self.at).map_err(|_| User32Case::BrokenMenuResource)?;
        Ok(address(Within { base: self.base, at }))
    }

    /// 次の 4 バイトの境へ進む。
    ///
    /// # 契約
    /// - 後: 位置は 4 の倍数で、前の位置より 4 以上は進まない @test(sake::guests menuload::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    const fn align(&mut self) {
        self.at = aligned(self.at);
    }

    /// 項目の見出しと番号と名前を読む。
    ///
    /// # 契約
    /// - 拒む: 尽きた雛形と、[`old_header`]・[`extended_header`] の拒む項目なら 誤り
    /// - 後: 見出しと、項目の番号 (古い形のサブメニューの項目は `None`)・名前・種類・状態・データの欄。拡張の形のサブメニューの項目は、文脈の番号も読み飛ばす @test(sake::guests menuload::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Form) -> Result<(Header, Fields), User32Case>)]
    fn item(&mut self, form: Form) -> Result<(Header, Fields), User32Case> {
        let refused = User32Case::UnmeasuredItemMark;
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
/// - 拒む: [`Reader::item`] の拒むもの、[`DEPTH_LIMIT`] より深い入れ子、ハンドルが尽きれば 誤り
/// - 後: 段の項目 (サブメニューは先に作ったハンドル) のメニューのハンドル @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menusep::the_default_host_matches_windows) @test(sake::guests menuload::the_default_host_matches_windows)
/// - 失敗: 変えうる menus, reader.at — 入れ子のサブメニューを作った後で止まる
#[flux_rs::spec(fn(&mut Reader, &mut Menus, Form, usize) -> Result<u32, User32Case>)]
fn parse(reader: &mut Reader<'_>, menus: &mut Menus, form: Form, depth: usize) -> Result<u32, User32Case> {
    if depth > DEPTH_LIMIT {
        return Err(User32Case::SubmenusTooDeep);
    }
    let mut menu = Menu::default();
    loop {
        let (header, fields) = reader.item(form)?;
        let sub = if header.popup { Some(parse(reader, menus, form, depth.saturating_add(1))?) } else { None };
        menu.items.push(Item::new(Fields { id: fields.id.or(sub), sub: Some(sub.absent(Absent::Unset, 0)), ..fields }));
        if header.last {
            break;
        }
    }
    menus.insert(menu).map(core::num::NonZeroU32::get).ok_or(User32Case::MenuHandlesExhausted)
}

/// 番地 `base` の雛形 `bytes` から新しいメニューを作る。
///
///
/// # Errors
/// 尽きた雛形、測っていない項目の印、深すぎる入れ子、尽きたハンドル。
///
/// # 契約
/// - 拒む: 尽きた雛形と [`parse`] の拒むものなら 誤り @test(a_cut_template_is_refused)
/// - 後: 新しいメニュー (サブメニューも新しく作る) のハンドル。知らない版なら `None` @test(sake::guests menuload::the_default_host_matches_windows)
/// - 失敗: 変えうる menus — サブメニューを作った後で止まる
#[flux_rs::spec(fn(&mut Menus, u32, &[u8]) -> Result<Option<u32>, User32Case>)]
pub fn build(menus: &mut Menus, base: u32, bytes: &[u8]) -> Result<Option<u32>, User32Case> {
    let mut reader = Reader { base, bytes, at: 0 };
    let (version, skip) = (reader.word()?, reader.word()?);
    let Some(form) = Form::of(version) else { return Ok(None) };
    reader.at = skipped(reader.at, skip);
    parse(&mut reader, menus, form, 0).map(Some)
}
