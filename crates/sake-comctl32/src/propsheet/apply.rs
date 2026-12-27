//! 適用と、開いたままのシートへの問い合わせ (PSM_CHANGED・PSM_GETCURRENTPAGEHWND)。

use super::*;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 適用の PSN_KILLACTIVE が戻った。
    #[save(1)]
    Checking {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の PSN_APPLY が戻った。
    #[save(2)]
    Committing {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後、適用のボタンの GetDlgItem が戻った。
    #[save(3)]
    Settling {
        #[save(1)]
        closing: Closing,
    },
    /// 適用のボタンを EnableWindow で使えなくした。
    #[save(4)]
    Settled {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後のシートへの DM_SETDEFID が戻った。
    #[save(5)]
    Redefaulted {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後の知らせ (-211) が戻った。シートは開いたまま。
    #[save(6)]
    Kept {
        #[save(1)]
        closing: Closing,
    },
    /// PSM_CHANGED の適用のボタンの GetDlgItem が戻った。
    #[save(7)]
    Changing,
    /// 適用のボタンを EnableWindow で使えるようにした。
    #[save(8)]
    Changed,
    /// PSM_GETCURRENTPAGEHWND の答えを SetWindowLongA で置いた。
    #[save(9)]
    Answered,
    /// 適用の後の見せ直しで、ページへの DM_SETDEFID が戻った。
    #[save(10)]
    Reactivated {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後、今のページを SetWindowPos で一番上にした。
    #[save(11)]
    Raised {
        #[save(1)]
        frame: Frame,
    },
    /// 適用のボタンへの BM_SETSTYLE が戻った。
    #[save(12)]
    Unstyled {
        #[save(1)]
        closing: Closing,
        #[save(2)]
        button: u32,
    },
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Checking { closing } => {
            accepted(result)?;
            tell(ctx, closing, Notice::ApplyNow, Stage::Committing { closing })
        }
        Stage::Committing { closing } => {
            accepted(result)?;
            // 二つ以上のページを作ったシートの適用は測っていない。
            if open_of(ctx, closing.hwnd)?.pages.iter().filter(|page| page.window != 0).count() > 1 {
                return Err(unsupported(API, Comctl32Case::SheetPages));
            }
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&closing.hwnd) {
                open.applied = true;
            }
            user32(ctx, "GetDlgItem", vec![closing.hwnd, APPLY_ID], Stage::Settling { closing })
        }
        // 使えなくする前に、既定のボタンの様式を外して描き直させる (guest/sheetapply.golden の適用のボタンの BM_SETSTYLE)。
        Stage::Settling { closing } => user32(ctx, "SendMessageA", vec![result, BM_SETSTYLE, 0, TRUE], Stage::Unstyled { closing, button: result }),
        Stage::Unstyled { closing, button } => user32(ctx, "EnableWindow", vec![button, 0], Stage::Settled { closing }),
        Stage::Settled { closing } => user32(ctx, "SendMessageA", vec![closing.hwnd, DM_SETDEFID, IDOK, 0], Stage::Redefaulted { closing }),
        Stage::Redefaulted { closing } => {
            // 適用の後は、開いた時と同じ順で今のページを見せ直す。
            let shown = open_of(ctx, closing.hwnd)?.shown.ok_or(unsupported(API, Comctl32Case::SheetMessage))?;
            let frame = Frame { after: After::Applying { closing }, ..shown };
            user32(ctx, "SetWindowPos", vec![frame.page, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE], Stage::Raised { frame })
        }
        Stage::Raised { frame } => activate(ctx, frame),
        Stage::Kept { closing } => {
            ctx.heap_return(closing.header, "適用の PSHNOTIFY")?;
            Ok(Reply::Return(0))
        }
        Stage::Changing => user32(ctx, "EnableWindow", vec![result, 1], Stage::Changed),
        Stage::Answered => Ok(Reply::Return(1)),
        Stage::Reactivated { closing } => tell(ctx, closing, Notice::Applied, Stage::Kept { closing }),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Changed => Ok(Reply::Return(0)),
    }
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

/// PSM_CHANGED(`page`): 適用のボタンを使えるようにする。
///
/// # 契約
/// - 拒む: 開いていないシートと、今のページの他の番号は `End`
/// - 後: 適用のボタンの GetDlgItem @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn changed(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, page: u32) -> Result<Reply, End> {
    if open_of(ctx, hwnd)?.page != page {
        return Err(unsupported(API, Comctl32Case::SheetMessage));
    }
    user32(ctx, "GetDlgItem", vec![hwnd, APPLY_ID], Stage::Changing)
}

/// PSM_GETCURRENTPAGEHWND: 今のページをメッセージの答えに置く。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: DWLP_MSGRESULT への SetWindowLongA @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn current(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let page = open_of(ctx, hwnd)?.page;
    user32(ctx, "SetWindowLongA", vec![hwnd, DWLP_MSGRESULT, page], Stage::Answered)
}
