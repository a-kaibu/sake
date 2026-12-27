//! ComboBoxEx32 の項目 (CBEM_INSERTITEMW・CBEM_GETITEMW・CB_SETCURSEL・CB_RESETCONTENT) と、親への知らせ。

use super::*;
use sake::win::api::TRUE;

/// CBEN_INSERTITEM と CBEN_DELETEITEM。
const INSERTED: u32 = 0xFFFF_FCDF;
const DELETED: u32 = 0xFFFF_FCDE;
/// CBEIF_TEXT・CBEIF_IMAGE・CBEIF_SELECTEDIMAGE・CBEIF_INDENT・CBEIF_LPARAM。
const TEXT: u32 = 0x01;
const IMAGE: u32 = 0x02;
const SELECTED: u32 = 0x04;
const INDENT: u32 = 0x10;
const LPARAM: u32 = 0x20;
/// 記録した項目の欄の組。
const MEASURED: u32 = TEXT | IMAGE | SELECTED | INDENT | LPARAM;
/// 項目の文字の長さの上限。
const TEXT_LIMIT: usize = 0x7FFF;
/// WM_SETTEXT。
const WM_SETTEXT: u32 = 0x000C;

/// 記録していない形の項目。
fn refused() -> End {
    unsupported(API, Comctl32Case::ComboExMessage)
}

/// NMCOMBOBOXEXW (NMHDR と COMBOBOXEXITEMW) をゲストのヒープに置いて親へ知らせ、戻ったら `stage` に番地を渡したもの。
///
/// # 契約
/// - 拒む: 置けなければ `End`
/// - 後: WM_NOTIFY の呼び出し @test(sake::guests comboex::the_default_host_matches_windows)
fn notify(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, words: [u32; 12], stage: impl FnOnce(u32) -> Stage) -> Result<Reply, End> {
    let (parent, id) = family(ctx, hwnd)?;
    let bytes = words.map(u32::to_le_bytes).concat();
    let block = crate::sheet::block_of(ctx, API, &bytes)?;
    user32(ctx, "SendMessageW", vec![parent.0, WM_NOTIFY, id, block], stage(block))
}

/// 番地 `at` の COMBOBOXEXITEMW の 9 語。
fn read(ctx: &mut Ctx<'_, '_, Comctl32>, at: u32) -> Result<Result<[u32; 9], Reply>, End> {
    ctx.read_or_raise::<[u32; 9]>(Va::new(at))
}

/// CBEM_INSERTITEMW: 項目を終わりに足して CBEN_INSERTITEM を知らせ、番号を返す。
///
/// # 契約
/// - 拒む: 文字・画像・選んだ画像・字下げの揃っていない項目、途中への追加、読めない文字なら `End`
/// - 後: 項目が増える @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 項目を足した後で知らせを置けない
pub(super) fn insert(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, at: u32) -> Result<Reply, End> {
    held(ctx.dll_mut(), hwnd)?;
    let [mask, index, text, room, image, selected, overlay, indent, lparam] = match read(ctx, at)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if mask & !LPARAM != MEASURED & !LPARAM || text == 0 || text == u32::MAX {
        return Err(refused());
    }
    let time = ctx.at();
    let found = match abi::read_wide(ctx.core().process, ctx.env(), Va::new(text), TEXT_LIMIT).or_raise(time)? {
        Ok(Some(found)) => found.units().to_vec(),
        Ok(None) => return Err(refused()),
        Err(reply) => return Ok(reply),
    };
    let lparam_given = if mask & LPARAM != 0 { lparam } else { 0 };
    let item = Item { text: found, image: image.cast_signed(), selected_image: selected.cast_signed(), indent: indent.cast_signed(), lparam: lparam_given };
    let number = held(ctx.dll_mut(), hwnd)?.items.append(index, item).ok_or_else(refused)?;
    let (_, id) = family(ctx, hwnd)?;
    // 知らせの項目の番号は、渡された番号 (-1 も) のまま。
    let words = [hwnd, id, INSERTED, mask, index, text, room, image, selected, overlay, indent, lparam];
    notify(ctx, hwnd, words, |block| Stage::Told(Some(block), number))
}

/// CBEM_GETITEMW: `at` の COMBOBOXEXITEMW に、求めた欄を書いて TRUE。
///
/// # 契約
/// - 拒む: 無い項目、記録していない欄、書けない番地なら `End`
/// - 後: 欄を書く。文字は呼び出し側の場所に終わりの NUL まで写す @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn get(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, at: u32) -> Result<Reply, End> {
    let [mask, index, text, room, ..] = match read(ctx, at)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let item = held(ctx.dll_mut(), hwnd)?.items.items.get(sake::guest::host_len(index)).cloned().ok_or_else(refused)?;
    if mask & !MEASURED != 0 {
        return Err(refused());
    }
    let fields = [(IMAGE, 16, item.image.cast_unsigned()), (SELECTED, 20, item.selected_image.cast_unsigned()), (INDENT, 28, item.indent.cast_unsigned()), (LPARAM, 32, item.lparam)];
    for (flag, offset, value) in fields {
        if mask & flag != 0 {
            write(ctx, at.wrapping_add(offset), &value.to_le_bytes())?;
        }
    }
    if mask & TEXT != 0 {
        // 場所に収まらない文字の切り方は測っていない。
        if item.text.len() >= sake::guest::host_len(room) {
            return Err(refused());
        }
        let bytes: Vec<u8> = item.text.into_iter().chain([0]).flat_map(u16::to_le_bytes).collect();
        write(ctx, text, &bytes)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `bytes` をゲストの番地 `at` に書く。
fn write(ctx: &mut Ctx<'_, '_, Comctl32>, at: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), bytes).or_unsupported(API, Comctl32Case::ComboExMessage)
}

/// CB_SETCURSEL: 項目を選んで Edit にその文字を置き、番号を返す。
///
/// # 契約
/// - 拒む: 無い項目 (-1 も) なら `End`
/// - 後: Edit へ WM_SETTEXT @test(sake::guests comboex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 選んだ後で文字を置けない
pub(super) fn choose(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32) -> Result<Reply, End> {
    let held = held(ctx.dll_mut(), hwnd)?;
    let edit = held.edit;
    let text = held.items.choose(index).ok_or_else(refused)?.to_vec();
    let bytes: Vec<u8> = text.into_iter().chain([0]).flat_map(u16::to_le_bytes).collect();
    let block = crate::sheet::block_of(ctx, API, &bytes)?;
    user32(ctx, "SendMessageW", vec![edit, WM_SETTEXT, 0, block], Stage::Told(Some(block), index))
}

/// CB_RESETCONTENT の残りの項目 `left` を、後ろから順に CBEN_DELETEITEM で知らせる。
///
/// # 契約
/// - 拒む: 知らせを置けなければ `End`
/// - 後: 項目の番号と lParam だけを知らせ、全て知らせたら TRUE @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn deleting(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, mut left: Vec<Item>) -> Result<Reply, End> {
    let Some(item) = left.pop() else {
        return Ok(Reply::Return(TRUE));
    };
    let number = u32::try_from(left.len()).map_err(|_| refused())?;
    let (_, id) = family(ctx, hwnd)?;
    let words = [hwnd, id, DELETED, LPARAM, number, 0, 0, 0, 0, 0, 0, item.lparam];
    notify(ctx, hwnd, words, |block| Stage::Deleting { hwnd, block, left })
}
