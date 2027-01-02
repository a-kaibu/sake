//! 一覧が親に送る、項目の知らせ (WM_MEASUREITEM・WM_DRAWITEM・WM_DELETEITEM)。

use sake_save::Save;
use sake::end::End;
use sake::guest::le_bytes;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake::win::state;
use crate::User;
use super::{Items, change, fits, unmeasured};
use super::super::super::seq::{Check, Param, Send, Step};
use super::super::super::{Family, Hwnd, Role};
use super::super::Derived;

/// WM_DRAWITEM。
const WM_DRAWITEM: u32 = 0x002B;
/// WM_MEASUREITEM。
const WM_MEASUREITEM: u32 = 0x002C;
/// WM_DELETEITEM。
const WM_DELETEITEM: u32 = 0x002D;
/// ODT_LISTBOX。
const ODT_LISTBOX: u32 = 2;
/// 高さを尋ねるときに入れておく高さ (日本語版の既定のフォントの高さ)。
const ASKED_HEIGHT: u32 = 18;

/// 項目の知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Note {
    /// 高さを尋ねる。
    Measure {
        /// 一覧。
        list: Hwnd,
        /// 番号。
        item: u32,
        /// itemData (足した文字の番地。Windows では変換した文字の番地で、実行ごとに違う)。
        data: u32,
    },
    /// 描かせる。
    Draw {
        /// 一覧。
        list: Hwnd,
        /// 番号。
        item: u32,
        /// ODA_*。
        action: u16,
        /// ODS_*。
        state: u16,
        /// 描く DC。
        dc: Hgdi,
    },
    /// 親が描くボタンを描かせる。
    Button {
        /// ボタン。
        button: Hwnd,
        /// ODA_*。
        action: u32,
        /// 描く DC。
        dc: Hgdi,
    },
    /// データを持つ項目を消した (普通の一覧、control::listbox)。
    Removed {
        /// 一覧。
        list: Hwnd,
        /// 番号。
        item: u32,
        /// 項目のデータ。
        data: u32,
    },
    /// 消した。
    Delete {
        /// 一覧。
        list: Hwnd,
        /// 番号。
        item: u32,
    },
}

/// 知らせ `note` を親に送る段。
///
/// # 契約
/// - 拒む: 子でない一覧は内部の不変条件の違反
/// - 後: 番号 (コントロールの id) と知らせを送る段。高さを尋ねる段は、答えを [`measured`] で覚える @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
pub(crate) fn step(user: &User, note: Note) -> Result<Step, End> {
    let (Note::Measure { list, .. } | Note::Draw { list, .. } | Note::Delete { list, .. } | Note::Removed { list, .. } | Note::Button { button: list, .. }) = note;
    let (message, check) = match note {
        Note::Measure { .. } => (WM_MEASUREITEM, Check::Measured(list)),
        Note::Draw { .. } | Note::Button { .. } => (WM_DRAWITEM, Check::Nothing),
        Note::Delete { .. } | Note::Removed { .. } => (WM_DELETEITEM, Check::Nothing),
    };
    let (parent, id) = family(user, list)?;
    Ok(Step::Send(Send { hwnd: parent, message, wparam: Param::Value(id), lparam: Param::Item(note), check }))
}

/// 一覧 `list` の親と番号。
///
/// # 契約
/// - 拒む: 子でない一覧は内部の不変条件の違反
/// - 後: 親と番号 @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<(Hwnd, u32), End>)]
fn family(user: &User, list: Hwnd) -> Result<(Hwnd, u32), End> {
    match user.window(list.0).map(|window| window.family) {
        Some(Family::Child { parent, id }) => Ok((parent, id)),
        Some(Family::Top | Family::Owned { .. }) | None => Err(state("子でない一覧")),
    }
}

/// 知らせ `note` の構造体のバイト (MEASUREITEMSTRUCT・DRAWITEMSTRUCT・DELETEITEMSTRUCT)。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウと、無い項目は内部の不変条件の違反
/// - 後: 種類 ODT_LISTBOX・コントロールの番号・項目の番号と、種類ごとの残り。項目のデータは 0 @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&User, Note) -> Result<Vec<u8>, End>)]
pub(crate) fn bytes(user: &User, note: Note) -> Result<Vec<u8>, End> {
    Ok(match note {
        Note::Button { button, action, dc } => crate::control::owner_bytes(user, (button, action), dc)?,
        Note::Measure { list, item, data } => le_bytes(&[ODT_LISTBOX, family(user, list)?.1, item, 0, ASKED_HEIGHT, data]),
        Note::Delete { list, item } => le_bytes(&[ODT_LISTBOX, family(user, list)?.1, item, list.0, 0]),
        Note::Removed { list, item, data } => le_bytes(&[ODT_LISTBOX, family(user, list)?.1, item, list.0, data]),
        Note::Draw { list, item, action, state: flags, dc } => {
            let window = user.window(list.0).ok_or(state("一覧のウィンドウが無い"))?;
            let (top, bottom) = items(user, list)?.span(item).ok_or(state("描く項目が無い"))?;
            le_bytes(&[ODT_LISTBOX, family(user, list)?.1, item, u32::from(action), u32::from(flags), list.0, dc.0, 0, top.cast_unsigned(), window.client().size().width, bottom.cast_unsigned(), 0])
        }
    })
}

/// 一覧 `list` の状態。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: その状態 @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
pub(super) fn items(user: &User, list: Hwnd) -> Result<&Items, End> {
    if let Some(Role::Derived(derived)) = user.window(list.0).map(|_| user.roles.of(list))
        && let Derived::ListBox(items) = derived.as_ref()
    {
        return Ok(items);
    }
    Err(state("一覧でないコントロール"))
}

/// 親が WM_MEASUREITEM に答えた後の MEASUREITEMSTRUCT `answer` の高さを、一覧 `list` の終わりの項目に覚える。
///
/// # 契約
/// - 拒む: 短い構造体は内部の不変条件の違反、クライアントに入り切らない項目は `End`
/// - 後: 終わりの項目の高さが itemHeight。壊された一覧なら何もしない @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 高さを覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, &[u8]) -> Result<(), End>)]
pub(crate) fn measured(ctx: &mut Ctx<'_, '_, User>, list: Hwnd, answer: &[u8]) -> Result<(), End> {
    let height = answer.get(16..20).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes).ok_or(state("MEASUREITEMSTRUCT の高さ"))?;
    if ctx.dll().window(list.0).is_none() {
        return Ok(());
    }
    let user = ctx.dll_mut();
    change(user, list, |items| {
        if let Some(entry) = items.entries.last_mut() {
            entry.height = height;
        }
    })?;
    if fits(user, list)? { Ok(()) } else { Err(unmeasured()) }
}
