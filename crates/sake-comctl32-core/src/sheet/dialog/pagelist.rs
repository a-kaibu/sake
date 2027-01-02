//! 開いた後のページの追加 (PSM_ADDPAGE・PSM_INSERTPAGE) と削除 (PSM_REMOVEPAGE) (guest/sheetpagelist.golden)。

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use super::messages::{DWLP_MSGRESULT, PSP_DLGINDIRECT, PSP_USECALLBACK, PSP_USEREFPARENT, PSP_USETITLE, TCM_DELETEITEM, TCM_INSERTITEMA, TCM_INSERTITEMW};
use super::{
    Asked, Closing, Export, Next, Procedure, Returns, Sheet, Sheets, Slot, Switch, Target, Told, allocate, call, call_after, closing, copy_of, done, gathering, open_of, page_fields, paging, refused, switching, value,
};
use crate::cases::Comctl32Case;
use crate::sheet::template;

/// 足すページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// シートのウィンドウ。
    pub hwnd: u32,
    /// 足すページのハンドル。
    pub handle: u32,
    /// 挿す場所 (その前のページの数)。
    pub index: u32,
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 足すページの TCITEM を置いた。
    Itemized { hwnd: u32, index: u32, encoding: Encoding },
    /// タブの TCM_INSERTITEM が戻った。`item` は TCITEM。
    Inserted { hwnd: u32, item: u32 },
    /// TCITEM を返して、答えを DWLP_MSGRESULT に置いた。
    Answered,
    /// 消すページが今のページで、タブの見出しを消した。
    Deleted { switch: Switch },
    /// 今でないページの見出しを消した。
    Removed { window: u32, handle: u32, template: u32 },
    /// 消したページを DestroyWindow で壊した。
    Destroyed { handle: u32, template: u32 },
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    if stage == Stage::Answered {
        return done(1);
    }
    let result = value(reply)?;
    match stage {
        Stage::Itemized { hwnd, index, encoding } => {
            let message = encoding.pick(TCM_INSERTITEMA, TCM_INSERTITEMW);
            let args = vec![hwnd, template::TAB_ID, message, index, result];
            call(Export::SendItem { encoding }, args, Stage::Inserted { hwnd, item: result })
        }
        Stage::Inserted { hwnd, item } => {
            let free = vec![(item, "足すページのタブの見出しの TCITEM")];
            call_after(free, Target::Export(Export::SetLong), vec![hwnd, DWLP_MSGRESULT, 1], Stage::Answered.into())
        }
        Stage::Deleted { switch } => {
            let Switch { closing, index, answer } = switch;
            let turn = super::Turn { hwnd: closing.hwnd, index, after: super::After::Switching { closing, answer } };
            Ok(switching::turned(vec![(closing.header, "ページを消す PSHNOTIFY")], turn))
        }
        Stage::Removed { window, handle, template } => {
            if window == 0 {
                return release(state, handle, template);
            }
            call(Export::Destroy, vec![window], Stage::Destroyed { handle, template })
        }
        Stage::Destroyed { handle, template } => release(state, handle, template),
        Stage::Answered => done(1),
    }
}

/// タブのシート `hwnd` の欄。ウィザードのページの追加と削除は測っていない。
fn sheet_of(state: &Sheets<'_>, hwnd: u32) -> Result<Sheet, sake_winapi::step::Halt> {
    let sheet = open_of(state.sheets, hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?.sheet;
    if sheet.wizard() {
        return Err(refused(Comctl32Case::SheetMessage));
    }
    Ok(sheet)
}

/// PSM_ADDPAGE(`handle`): 終わりに足す。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: ひな形を探す @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn add(state: &mut Sheets<'_>, hwnd: u32, handle: u32) -> Procedure {
    let index = u32::try_from(open_of(state.sheets, hwnd)?.pages.len()).map_err(|_| refused(Comctl32Case::SheetPages))?;
    start(state, Pending { hwnd, handle, index })
}

/// PSM_INSERTPAGE(`at`, `handle`): `at` が 0xFFFF 以下なら挿した後の番号、他はその後ろに挿すページのハンドル
/// (guest/sheetpagelist.golden の inserted before)。
///
/// # 契約
/// - 拒む: 終わりより後の番号と、シートに無いハンドルと、[`start`] の拒むもの
/// - 後: ひな形を探す @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn insert(state: &mut Sheets<'_>, hwnd: u32, at: u32, handle: u32) -> Procedure {
    let open = open_of(state.sheets, hwnd)?;
    let index = if at > 0xFFFF {
        position(open, at.wrapping_add(super::PAGE_HEAD)).ok_or_else(|| refused(Comctl32Case::SheetPages))?.saturating_add(1)
    } else if sake_num::host_len(at) <= open.pages.len() {
        at
    } else {
        return Err(refused(Comctl32Case::SheetPages));
    };
    // 知らせる番号が今のページから外れたシートへの挿入は測っていない。
    if open.notified() != open.page {
        return Err(refused(Comctl32Case::SheetPages));
    }
    start(state, Pending { hwnd, handle, index })
}

/// 写しが `copy` のページの番号。
fn position(open: &super::Open, copy: u32) -> Option<u32> {
    let found = open.pages.iter().position(|page| page.copy == copy)?;
    u32::try_from(found).ok()
}

/// 足すページのひな形を探す。
///
/// # 契約
/// - 拒む: ウィザード、知らないハンドル、A と W の違うページ、旗が PSP_DLGINDIRECT・PSP_USETITLE・PSP_USECALLBACK・PSP_USEREFPARENT の他のもの
/// - 後: 資源の FindResource かタブの見出し @test(sake::guests sheetpagelist::the_default_host_matches_windows)
fn start(state: &mut Sheets<'_>, pending: Pending) -> Procedure {
    let sheet = sheet_of(state, pending.hwnd)?;
    let copy = copy_of(state.pages, pending.handle)?;
    let encoding = state.pages.get(&pending.handle).ok_or_else(|| refused(Comctl32Case::UnknownPage))?.encoding();
    if encoding != sheet.encoding {
        return Err(refused(Comctl32Case::MixedPages));
    }
    let [_, flags, instance, pointer, ..] = page_fields(&mut state.guest, copy)?;
    if flags & !(PSP_DLGINDIRECT | PSP_USETITLE | PSP_USECALLBACK | PSP_USEREFPARENT) != 0 {
        return Err(refused(Comctl32Case::SheetPageShape));
    }
    if flags & PSP_DLGINDIRECT == 0 {
        return gathering::load(sheet.encoding, instance, pointer, gathering::Wanted::Adding(pending));
    }
    placed(state, pending, pointer, false)
}

/// ひな形 `template` の足すページを並びに挿して、タブの見出しを足す。
///
/// # 契約
/// - 拒む: 開いていないシートと、読めないページ
/// - 後: TCITEM のブロックを取る @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn placed(state: &mut Sheets<'_>, Pending { hwnd, handle, index }: Pending, template: u32, copied: bool) -> Procedure {
    let sheet = sheet_of(state, hwnd)?;
    let copy = copy_of(state.pages, handle)?;
    let (title, encoding) = paging::title_of(state, sheet.encoding, copy, template)?;
    let open = state.sheets.get_mut(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let at = sake_num::host_len(index).min(open.pages.len());
    if at < open.pages.len() && index <= open.active {
        open.active = open.active.saturating_add(1);
    }
    open.pages.insert(at, Slot { copy, window: 0, template, copied, changed: false, placed: false });
    allocate(Vec::new(), paging::item(title, None), Stage::Itemized { hwnd, index, encoding })
}

/// PSM_REMOVEPAGE(`index`, `handle`): ハンドルがあればそのページ、無ければ番号のページを消す。無いページは何もしないで 0。今のページは、前のページ
/// (始めのページを消すなら次のページ) へ切り替えてから消す。
///
/// # 契約
/// - 拒む: ウィザードと、残りが無くなる削除
/// - 後: PSN_KILLACTIVE か、タブの見出しの削除か、0 @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn remove(state: &mut Sheets<'_>, hwnd: u32, index: u32, handle: u32) -> Procedure {
    sheet_of(state, hwnd)?;
    let open = open_of(state.sheets, hwnd)?;
    let found = if handle == 0 { (sake_num::host_len(index) < open.pages.len()).then_some(index) } else { position(open, handle.wrapping_add(super::PAGE_HEAD)) };
    let Some(found) = found else { return done(0) };
    if open.pages.len() < 2 || open.notified() != open.page && open.pages.get(sake_num::host_len(found)).is_some_and(|slot| slot.window == open.page) {
        return Err(refused(Comctl32Case::SheetPages));
    }
    let slot = *open.pages.get(sake_num::host_len(found)).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    if slot.window == open.page {
        return closing::begin(state, hwnd, closing::Intent::Remove(found));
    }
    let open = state.sheets.get_mut(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    open.pages.remove(sake_num::host_len(found));
    let next = Stage::Removed { window: slot.window, handle: slot.copy.wrapping_sub(super::PAGE_HEAD), template: freed(slot) };
    delete_tab(hwnd, found, next.into())
}

/// 返すひな形の写し (写しでなければ 0)。
pub(super) const fn freed(slot: Slot) -> u32 {
    if slot.copied { slot.template } else { 0 }
}

/// タブの `index` 番目の見出しを消す。
pub(super) fn delete_tab(hwnd: u32, index: u32, next: Next) -> Procedure {
    call(Export::SendItem { encoding: Encoding::Ansi }, vec![hwnd, template::TAB_ID, TCM_DELETEITEM, index, 0], next)
}

/// 今のページの PSN_KILLACTIVE の後: 消すページを並びから抜き、見出しを消して、切り替える先を決める。
///
/// # 契約
/// - 拒む: 開いていないシートと、無いページ
/// - 後: タブの見出しの削除 @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn delete_current(state: &mut Sheets<'_>, Switch { closing, index, .. }: Switch) -> Procedure {
    let open = state.sheets.get_mut(&closing.hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let at = sake_num::host_len(index);
    let slot = *open.pages.get(at).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    open.pages.remove(at);
    // 切り替える先を消す前の番号 (始めのページを消すなら 1、他は前) が知らせる番号に残る。
    open.active = if index == 0 { 1 } else { index.saturating_sub(1) };
    let answer = Asked::Removal { handle: slot.copy.wrapping_sub(super::PAGE_HEAD), template: freed(slot) };
    let switch = Switch { closing: Closing { page: slot.window, ..closing }, index: index.saturating_sub(1), answer };
    delete_tab(closing.hwnd, index, Stage::Deleted { switch }.into())
}

/// 切り替え終えた後: 消したページのウィンドウ `window` を壊す。
///
/// # 契約
/// - 後: DestroyWindow @test(sake::guests sheetpagelist::the_default_host_matches_windows)
pub(super) fn destroy(state: &Sheets<'_>, hwnd: u32, window: u32, handle: u32, template: u32) -> Procedure {
    open_of(state.sheets, hwnd)?;
    call(Export::Destroy, vec![window], Stage::Destroyed { handle, template })
}

/// 消したページを解く: PSPCB_RELEASE を呼び、写しのひな形を返して 0。
fn release(state: &mut Sheets<'_>, handle: u32, template: u32) -> Procedure {
    let free: Returns = (template != 0).then_some((template, "消したページのひな形の写しのブロック")).into_iter().collect();
    closing::release_page(state, free, handle.wrapping_add(super::PAGE_HEAD), closing::Stage::Dropped { page: handle })
}
