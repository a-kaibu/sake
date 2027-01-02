//! ページ一つのひな形、タブの見出し、ダイアログの作成。

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::messages::{PSP_USETITLE, TCIF_IMAGE, TCIF_TEXT, TCM_INSERTITEMA, TCM_INSERTITEMW};
use super::tabicon;
use super::{Export, Next, Procedure, Returns, Sheet, Sheets, Slot, call, copy_of, handles, opening, page_fields, refused, words};
use crate::cases::Comctl32Case;
use crate::sheet::template;

/// 並び `block` の `index` 番目のページのひな形の番地と、閉じる時に返す写しか (1) どうか (0)。
pub(super) fn found(state: &mut Sheets<'_>, block: u32, index: u32) -> Result<[u32; 2], Halt> {
    words(&mut state.guest, block.wrapping_add(index.wrapping_mul(8)))
}

/// `address` のひな形の見出し。
///
/// # 契約
/// - 拒む: 読めないひな形
/// - 後: 様式と大きさの位置 @test(sake::guests sheetres::the_default_host_matches_windows)
pub(super) fn head(state: &mut Sheets<'_>, address: u32) -> Result<template::Head, Halt> {
    let unreadable = || refused(Comctl32Case::SheetPageShape);
    let start = state.guest.read_vec(Va::new(address), template::HEAD_PREFIX).map_err(|_| unreadable())?;
    template::head(&start).ok_or_else(unreadable)
}

/// `index` 番目のページのひな形の大きさ (cx と cy の 4 バイト)。
///
/// # 契約
/// - 拒む: 読めないひな形
/// - 後: 大きさ @test(sake::guests sheetres::the_default_host_matches_windows)
pub(super) fn extent(state: &mut Sheets<'_>, block: u32, index: u32) -> Result<u32, Halt> {
    let [address, _] = found(state, block, index)?;
    let head = head(state, address)?;
    let [size] = words::<1>(&mut state.guest, address.wrapping_add(head.size_at))?;
    Ok(size)
}

/// ひな形の題名の番地。メニューとクラスの後にある。
fn caption(state: &mut Sheets<'_>, address: u32) -> Result<u32, Halt> {
    let unreadable = || refused(Comctl32Case::SheetPageShape);
    let mut at = address.wrapping_add(head(state, address)?.menu_at);
    for _ in 0..2 {
        let [first] = words::<1>(&mut state.guest, at)?;
        // 0xFFFF は番号、他は終わりの 0 までの文字列。
        let units = if first & 0xFFFF == 0xFFFF {
            2
        } else {
            let text = state.guest.wide_string(Va::new(at), usize::MAX).map_err(|_| unreadable())?.ok_or_else(unreadable)?;
            u32::try_from(text.len()).map_err(|_| unreadable())?.saturating_add(1)
        };
        at = at.wrapping_add(units.wrapping_mul(2));
    }
    Ok(at)
}

/// ハンドルの並び `all` の `index` 番目のページの写しと、その初めの 10 語。
///
/// # 契約
/// - 拒む: 無いページ、知らないハンドル、読めない写し
/// - 後: 写しの番地と語 @test(sake::guests sheetres::the_default_host_matches_windows)
pub(super) fn page_at(state: &mut Sheets<'_>, all: &[u32], index: u32) -> Result<(u32, [u32; 10]), Halt> {
    let handle = all.get(sake_num::host_len(index)).copied().ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    let copy = copy_of(state.pages, handle)?;
    Ok((copy, page_fields(&mut state.guest, copy)?))
}

/// 写しが `copy` でひな形が `template` のページの題名の番地と、その文字種。題名は PSP_USETITLE の pszTitle か、ひな形の題名 (UTF-16)。
///
/// # 契約
/// - 拒む: 読めないページ
/// - 後: 題名の番地 @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetres::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
pub(super) fn title_of(state: &mut Sheets<'_>, encoding: Encoding, copy: u32, template: u32) -> Result<(u32, Encoding), Halt> {
    let [_, flags, _, _, _, title, ..] = page_fields(&mut state.guest, copy)?;
    if flags & PSP_USETITLE != 0 {
        return Ok((title, encoding));
    }
    Ok((caption(state, template)?, Encoding::Wide))
}

/// 開く時の `index` 番目のタブの見出しの TCITEM を置く。
///
/// # 契約
/// - 拒む: 読めないページ
/// - 後: TCITEM のブロックを取る @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetres::the_default_host_matches_windows)
pub(super) fn insert_tab(state: &mut Sheets<'_>, free: Returns, sheet: Sheet, hwnd: u32, index: u32) -> Procedure {
    let all = handles(&mut state.guest, sheet.list, sheet.pages)?;
    let (copy, _) = page_at(state, &all, index)?;
    let [address, _] = found(state, sheet.templates, index)?;
    let (title, encoding) = title_of(state, sheet.encoding, copy, address)?;
    let [_, flags, _, _, icon, ..] = page_fields(&mut state.guest, copy)?;
    let pending = tabicon::Pending { sheet, hwnd, index, encoding, title };
    tabicon::begin(free, pending, flags, icon)
}

/// 見出しが `title` で像が `image` の TCITEM のバイト。
pub(super) fn item(title: u32, image: Option<u32>) -> Vec<u8> {
    match image {
        Some(image) => super::bytes_of(&[TCIF_TEXT | TCIF_IMAGE, 0, 0, title, 0, image, 0]),
        None => super::bytes_of(&[TCIF_TEXT, 0, 0, title, 0, 0, 0]),
    }
}

/// TCITEM `item` をタブに足す。
pub(super) fn insert_item(sheet: Sheet, hwnd: u32, item: u32, index: u32, encoding: Encoding) -> Procedure {
    let message = encoding.pick(TCM_INSERTITEMA, TCM_INSERTITEMW);
    let args = vec![hwnd, template::TAB_ID, message, index, item];
    call(Export::SendItem { encoding }, args, opening::Stage::Inserted { sheet, hwnd, item, index })
}

/// ひな形 `address` の様式を書き換えて、写し `sheet.page` のページのダイアログを作る。資源のひな形はすでに写し。
///
/// # 契約
/// - 拒む: 読めないひな形
/// - 後: CreateDialogIndirectParam の呼び出し (lParam はページの写し) @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetres::the_default_host_matches_windows)
/// - 失敗: 変えうる メモリ — ひな形を書いた後で止まる
pub(super) fn create_page(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32, address: u32, next: impl Into<Next>) -> Procedure {
    let shape = || refused(Comctl32Case::SheetPageShape);
    let head = head(state, address)?;
    let at = address.wrapping_add(head.style_at);
    let [given] = words::<1>(&mut state.guest, at)?;
    state.guest.write(Va::new(at), &template::page_style(given).to_le_bytes()).map_err(|_| shape())?;
    let [_, _, instance, _, _, _, proc, ..] = page_fields(&mut state.guest, sheet.page)?;
    call(Export::CreateDialog { encoding: sheet.encoding }, vec![instance, address, hwnd, proc, sheet.page], next)
}

/// シート `sheet` の全てのページ (まだウィンドウは無い)。作れず除いた始めのページは含まず、そのハンドルは解いてあるので引かない。
///
/// # 契約
/// - 拒む: 読めない配列と、知らないページのハンドル
/// - 後: ページの数だけの写しとひな形 @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn slots(state: &mut Sheets<'_>, sheet: Sheet) -> Result<Vec<Slot>, sake_winapi::step::Halt> {
    // ページが一つのシートは始めのページの写しだけを持てばよい。
    let copies = if sheet.pages == 1 {
        vec![(0, sheet.page)]
    } else {
        let listed = handles(&mut state.guest, sheet.list, sheet.pages)?;
        let mut copies = Vec::new();
        for (index, handle) in (0_u32..).zip(listed) {
            if sheet.dropped != Some(index) {
                copies.push((index, copy_of(state.pages, handle)?));
            }
        }
        copies
    };
    let mut pages = Vec::new();
    for (index, copy) in copies {
        let [template, copied] = found(state, sheet.templates, index)?;
        pages.push(Slot { copy, window: 0, template, copied: copied != 0, changed: false, placed: false });
    }
    Ok(pages)
}
