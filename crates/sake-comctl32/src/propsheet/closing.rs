//! シートを閉じる (OK・Cancel): 今のページと全てのページへの PSN の知らせと、ページの解放。

use super::*;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// DialogBoxIndirectParamA が戻った。`block` は枠のひな形、`cookie` は WM_INITDIALOG へ渡した欄。
    #[save(1)]
    Closed {
        #[save(1)]
        block: u32,
        #[save(2)]
        cookie: u32,
        /// phpage の配列の番地。ページが一つのシートの保存は持たない。
        #[save(3, absent = 0)]
        list: u32,
        /// ページの数。
        #[save(4, absent = 1)]
        count: u32,
    },
    /// PSN_KILLACTIVE が戻った。
    #[save(2)]
    Leaving {
        #[save(1)]
        closing: Closing,
    },
    /// PSN_APPLY が戻った。
    #[save(3)]
    Applying {
        #[save(1)]
        closing: Closing,
        /// 知らせたページの番号。
        #[save(2, absent = 0)]
        index: u32,
    },
    /// 適用の後の知らせ (-211) が戻った。
    #[save(4)]
    Applied {
        #[save(1)]
        closing: Closing,
        /// 知らせたページの番号。
        #[save(2, absent = 0)]
        index: u32,
    },
    /// sakeuser32 の FinishDialog が戻った。
    #[save(5)]
    Ended,
    /// 閉じたシートのページの PSPCB_RELEASE が戻った。`result` は DialogBoxIndirectParamA の答え。
    #[save(6)]
    Releasing {
        #[save(1)]
        page: u32,
        #[save(2)]
        result: u32,
        /// phpage の配列の番地。
        #[save(3, absent = 0)]
        list: u32,
        /// まだ解いていない前の方のページの数。
        #[save(4, absent = 0)]
        left: u32,
    },
    /// PSN_QUERYCANCEL が戻った。
    #[save(7)]
    Cancelling {
        #[save(1)]
        closing: Closing,
    },
    /// PSN_RESET が戻った。
    #[save(8)]
    Reset {
        #[save(1)]
        closing: Closing,
        /// 知らせたページの番号。
        #[save(2, absent = 0)]
        index: u32,
    },
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Closed { block, cookie, list, count } => {
            let [_, _, _, page] = words::<4>(ctx, cookie)?;
            for taken in [block, cookie] {
                ctx.heap_return(taken, "プロパティシートの枠のブロック")?;
            }
            if count == 1 {
                let handle = crate::sheet::handle_of(page);
                return crate::sheet::release_of(ctx, page, after(Stage::Releasing { page: handle, result, list, left: 0 }));
            }
            release(ctx, list, count, result)
        }
        Stage::Releasing { page, result, list, left } => {
            crate::sheet::released(ctx, page)?;
            release(ctx, list, left, result)
        }
        Stage::Leaving { closing } => {
            accepted(result)?;
            apply_from(ctx, closing, 0)
        }
        Stage::Applying { closing, index } => {
            accepted(result)?;
            apply_from(ctx, closing, index.saturating_add(1))
        }
        Stage::Applied { closing, index } => applied_before(ctx, closing, index),
        Stage::Cancelling { closing } => {
            accepted(result)?;
            reset_from(ctx, closing, 0)
        }
        Stage::Reset { closing, index } => reset_from(ctx, closing, index.saturating_add(1)),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Ended => Ok(Reply::Return(0)),
    }
}

/// ページを後ろから順に解く。残りの `left` 個が無くなれば PropertySheetA が `result` を返す。
///
/// # 契約
/// - 拒む: 読めない配列と、知らないページのハンドルは `End`
/// - 後: PSPCB_RELEASE の呼び返しか、戻り値 @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn release(ctx: &mut Ctx<'_, '_, Comctl32>, list: u32, left: u32, result: u32) -> Result<Reply, End> {
    if left == 0 {
        return Ok(Reply::Return(result));
    }
    let mut found = handles(ctx, list, left)?;
    let Some(handle) = found.pop() else { return Ok(Reply::Return(result)) };
    let copy = copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?;
    let left = u32::try_from(found.len()).map_err(|_| unsupported(API, Comctl32Case::SheetPages))?;
    crate::sheet::release_of(ctx, copy, after(Stage::Releasing { page: handle, result, list, left }))
}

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
pub(super) fn tell(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, notice: Notice, stage: impl Into<super::Stage>) -> Result<Reply, End> {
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
