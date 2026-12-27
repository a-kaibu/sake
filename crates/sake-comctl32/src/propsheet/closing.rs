//! シートを閉じる (OK・Cancel) と適用: 今のページと全てのページへの PSN の知らせ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::{Dll, unsupported};
use sake::win::ctx::Ctx;

use crate::Comctl32;
use crate::cases::Comctl32Case;
use crate::sheet::block_of;
use super::messages::*;
use super::state::*;
use super::{Stage, call, created_before, created_from, open_of, user32};

/// 開いているシート `hwnd` を閉じ始める。PSHNOTIFY のブロックを取る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: シートと今のページと PSHNOTIFY の番地 @test(sake::guests sheetone::the_default_host_matches_windows)
pub(super) fn closing(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Closing, End> {
    let page = open_of(ctx, hwnd)?.page;
    let header = block_of(ctx, API, &[0; 16])?;
    Ok(Closing { hwnd, page, header })
}

/// シート `hwnd` の OK: 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: PSN_KILLACTIVE の SendMessageA @test(sake::guests sheetone::the_default_host_matches_windows)
pub(super) fn accept(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let closing = closing(ctx, hwnd)?;
    tell(ctx, closing, Notice::KillActive, Stage::Leaving { closing })
}

/// シート `hwnd` の Cancel: 今のページに PSN_QUERYCANCEL を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: PSN_QUERYCANCEL の SendMessageA @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn cancel(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let closing = closing(ctx, hwnd)?;
    tell(ctx, closing, Notice::QueryCancel, Stage::Cancelling { closing })
}

/// シート `hwnd` の適用: 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: PSN_KILLACTIVE の SendMessageA @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn apply_now(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let closing = closing(ctx, hwnd)?;
    tell(ctx, closing, Notice::KillActive, Stage::Checking { closing })
}

/// `from` 番目からの作ったページに順に PSN_APPLY を送る。送り終えれば後ろから -211 を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: SendMessageA @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn apply_from(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, from: u32) -> Result<Reply, End> {
    let open = open_of(ctx, closing.hwnd)?;
    let Some((index, page)) = created_from(&open, from) else {
        let end = u32::try_from(open.pages.len()).map_err(|_| unsupported(API, Comctl32Case::SheetPages))?;
        return applied_before(ctx, closing, end);
    };
    let closing = Closing { page, ..closing };
    tell(ctx, closing, Notice::Apply, Stage::Applying { closing, index })
}

/// `end` 番目より前の作ったページに後ろから順に -211 を送る。送り終えればシートを 1 で終える。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: SendMessageA か FinishDialog @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn applied_before(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, end: u32) -> Result<Reply, End> {
    let Some((index, page)) = created_before(&open_of(ctx, closing.hwnd)?, end) else {
        return finish(ctx, closing, 1);
    };
    let closing = Closing { page, ..closing };
    tell(ctx, closing, Notice::Applied, Stage::Applied { closing, index })
}

/// `from` 番目からの作ったページに順に PSN_RESET を送る。送り終えればシートを終える (適用していれば 1)。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: SendMessageA か FinishDialog @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn reset_from(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, from: u32) -> Result<Reply, End> {
    let open = open_of(ctx, closing.hwnd)?;
    let Some((index, page)) = created_from(&open, from) else {
        return finish(ctx, closing, u32::from(open.applied));
    };
    let closing = Closing { page, ..closing };
    tell(ctx, closing, Notice::Reset, Stage::Reset { closing, index })
}

/// 閉じるシートの今のページに知らせ `notice` を送る。
///
/// # 契約
/// - 拒む: PSHNOTIFY を書けなければ `End`
/// - 後: SendMessageA @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn tell(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, notice: Notice, stage: Stage) -> Result<Reply, End> {
    let header = [closing.hwnd, 0, notice.code(), notice.lparam()].map(u32::to_le_bytes).concat();
    sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(closing.header), &header), API, Comctl32Case::OutOfHeap)?;
    user32(ctx, "SendMessageA", vec![closing.page, WM_NOTIFY, 0, closing.header], stage)
}

/// 閉じるシートの知らせを終えて、ダイアログを `result` で終える。
///
/// # 契約
/// - 後: sakeuser32 の FinishDialog @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn finish(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, result: u32) -> Result<Reply, End> {
    ctx.heap_return(closing.header, "閉じるシートの PSHNOTIFY")?;
    ctx.dll_mut().sheets.remove(&closing.hwnd);
    let target = ctx.whole().0.api_gate(Dll::Sakeuser32, "FinishDialog")?;
    Ok(call(target, vec![closing.hwnd, result], Stage::Ended))
}

/// ページが 0 (続ける) の他を答えれば拒む。
pub(super) fn accepted(result: u32) -> Result<(), End> {
    if result == 0 { Ok(()) } else { Err(unsupported(API, Comctl32Case::SheetNotify)) }
}
