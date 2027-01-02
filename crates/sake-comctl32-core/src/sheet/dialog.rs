//! プロパティシートの本体 (comctl32 の `PropertySheetA`・`PropertySheetW` と `PropSheetDlgProc`)。
//!
//! シートは user32 の `DialogBoxIndirectParamA` で開くモーダルのダイアログで、手続きは comctl32 の `PropSheetDlgProc`。枠のひな形
//! ([`super::template`]) は PSCB_PRECREATE の呼び返しへ書き換えられる形で渡し、タブのコントロールは WM_INITDIALOG で作る。その後、
//! 始めのページを user32 の `CreateDialogIndirectParamA` で作り、ページの大きさに合わせてシートと子を置き直して PSN_SETACTIVE を
//! 送る。順は Windows 実機 (guest/sheetinit.golden・guest/sheetpage.golden) で測った。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use super::calls::SheetPage;
use crate::cases::Comctl32Case;

mod activation;
mod apply;
mod asks;
mod caption;
mod closing;
mod discard;
mod entry;
mod gathering;
mod icon;
mod messages;
mod modeless;
mod notifying;
mod next;
mod opening;
mod pagelist;
mod paging;
mod placing;
mod posted;
mod premature;
mod proc;
mod state;
mod starting;
mod stepping;
mod switching;
mod tabicon;
#[cfg(test)]
mod tests;

pub use asks::{Export, Request, Target, Told};
pub use entry::PropertySheet;
pub use next::Next;
pub use proc::SheetProc;
pub use state::{After, Asked, Closing, Frame, Open, Sheet, Slot, Switch, Turn};
use state::Notice;
use super::redirect::Way;

/// 手続きの借りるもの。
pub struct Sheets<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 作ったページ (ハンドルごと)。
    pub pages: &'a mut BTreeMap<u32, SheetPage>,
    /// 開いているシート (ウィンドウごと)。
    pub sheets: &'a mut BTreeMap<u32, Open>,
}

type Procedure = Result<Step<Request, Next>, Halt>;

/// 写しの前の、ページの見出しの長さ (ハンドルは見出しの番地)。
const PAGE_HEAD: u32 = 8;

const fn done(value: u32) -> Procedure {
    Ok(Step::Done(Answer::new(value)))
}

fn refused(case: Comctl32Case) -> Halt {
    Halt::Refused(case.into())
}

const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("プロパティシートの手続きの頼みと答えが合わない"))
}

/// 呼び出しの前に返すヒープのブロック。
type Returns = Vec<(u32, &'static str)>;

/// `free` のブロックを返してから `target` を `args` で呼び、戻ったら `next`。
const fn call_after(free: Returns, target: Target, args: Vec<u32>, next: Next) -> Procedure {
    Ok(Step::Ask(Request::Call { free, target, args }, next))
}

/// DLL の関数 `export` を呼ぶ。
fn call(export: Export, args: Vec<u32>, next: impl Into<Next>) -> Procedure {
    call_after(Vec::new(), Target::Export(export), args, next.into())
}

/// ゲストの関数 `target` を呼ぶ。
fn guest_call(target: u32, args: Vec<u32>, next: impl Into<Next>) -> Procedure {
    call_after(Vec::new(), Target::Guest(target), args, next.into())
}

/// `free` のブロックを返してから、`bytes` の写しのヒープのブロックを取る。
fn allocate(free: Returns, bytes: Vec<u8>, next: impl Into<Next>) -> Procedure {
    Ok(Step::Ask(Request::Allocate { free, bytes }, next.into()))
}

/// `free` のブロックを返して `next`。
fn give_back(free: Returns, next: impl Into<Next>) -> Procedure {
    Ok(Step::Ask(Request::Free(free), next.into()))
}

/// 答えの値。
const fn value(reply: Told) -> Result<u32, Halt> {
    match reply {
        Told::Value(value) => Ok(value),
        Told::Done => Err(mismatched()),
    }
}

/// 語の列のバイト。
fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// `address` の 4 バイトの語を `N` 個。
///
/// # 契約
/// - 拒む: 読めない番地
/// - 後: 語 @test(sake::guests sheetinit::the_default_host_matches_windows)
fn words<const N: usize>(guest: &mut Guest<'_>, address: u32) -> Result<[u32; N], Halt> {
    refuse_fault(guest.words::<N>(Va::new(address)), Comctl32Case::SheetShape)
}

/// ページの写し `page` の初めの 10 語。
fn page_fields(guest: &mut Guest<'_>, page: u32) -> Result<[u32; 10], Halt> {
    words(guest, page)
}

/// phpage の配列 `list` の `count` 個のハンドル。
///
/// # 契約
/// - 拒む: 読めない配列
/// - 後: ハンドル @test(sake::guests sheettabs::the_default_host_matches_windows)
fn handles(guest: &mut Guest<'_>, list: u32, count: u32) -> Result<Vec<u32>, Halt> {
    let mut handles = Vec::new();
    let mut at = list;
    for _ in 0..count {
        let [handle] = words::<1>(guest, at)?;
        handles.push(handle);
        at = at.wrapping_add(4);
    }
    Ok(handles)
}

/// ハンドル `page` のページの写し (PROPSHEETPAGE) の番地。
///
/// # 契約
/// - 拒む: 作ったページでないハンドル
/// - 後: 写しの番地 @test(sake::guests sheetpage::the_default_host_matches_windows)
fn copy_of(pages: &BTreeMap<u32, SheetPage>, page: u32) -> Result<u32, Halt> {
    if !pages.contains_key(&page) {
        return Err(refused(Comctl32Case::UnknownPage));
    }
    Ok(page.wrapping_add(PAGE_HEAD))
}

/// 開いているシート `hwnd`。
fn open_of(sheets: &BTreeMap<u32, Open>, hwnd: u32) -> Result<&Open, Halt> {
    sheets.get(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))
}

/// ページごとの pszTemplate (pResource)。
///
/// # 契約
/// - 拒む: 読めないページ
/// - 後: ページの数だけの値 @test(sake::guests sheetactive::the_default_host_matches_windows)
fn templates_of(guest: &mut Guest<'_>, pages: &[Slot]) -> Result<Vec<u32>, Halt> {
    let mut templates = Vec::new();
    for page in pages {
        let [_, _, _, pointer, ..] = page_fields(guest, page.copy)?;
        templates.push(pointer);
    }
    Ok(templates)
}

/// `from` 番目からのウィンドウのある始めのページ (番号とウィンドウ)。
fn created_from(open: &Open, from: u32) -> Option<(u32, u32)> {
    let mut index = 0_u32;
    for page in &open.pages {
        if index >= from && page.window != 0 {
            return Some((index, page.window));
        }
        index = index.saturating_add(1);
    }
    None
}

/// `end` 番目より前のウィンドウのある終わりのページ (番号とウィンドウ)。
fn created_before(open: &Open, end: u32) -> Option<(u32, u32)> {
    let mut index = 0_u32;
    let mut found = None;
    for page in &open.pages {
        if index < end && page.window != 0 {
            found = Some((index, page.window));
        }
        index = index.saturating_add(1);
    }
    found
}
