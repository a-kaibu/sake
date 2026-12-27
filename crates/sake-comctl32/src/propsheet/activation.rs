//! ページを有効にする: PSN_SETACTIVE、表示、初期フォーカスと既定のボタン。

use super::*;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSN_SETACTIVE の SendMessageA が戻った。
    #[save(1)]
    Activated,
    /// PSN_SETACTIVE が戻った。`header` は NMHDR。
    #[save(2)]
    Selected {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        header: u32,
    },
    /// ページを ShowWindow した。
    #[save(3)]
    Shown {
        #[save(1)]
        frame: Frame,
    },
    /// 初期フォーカスの候補の GetNextDlgTabItem が戻った。
    #[save(4)]
    Chosen {
        #[save(1)]
        frame: Frame,
    },
    /// 候補の WM_GETDLGCODE が戻った。
    #[save(5)]
    Coded {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
    },
    /// PSN_QUERYINITIALFOCUS が戻った。`header` は PSHNOTIFY。
    #[save(6)]
    Queried {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
        #[save(3)]
        header: u32,
    },
    /// 候補へ SetFocus した。
    #[save(7)]
    Held {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
    },
    /// フォーカスの移った後の WM_GETDLGCODE が戻った。
    #[save(8)]
    Recoded {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
    },
    /// 候補の GetDlgCtrlID が戻った。
    #[save(9)]
    Numbered {
        #[save(1)]
        frame: Frame,
    },
    /// ページへの DM_SETDEFID が戻った。
    #[save(10)]
    Defaulted,
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Activated => Err(unsupported(API, Comctl32Case::SheetNotify)),
        Stage::Selected { frame, header } => {
            ctx.heap_return(header, "PSN_SETACTIVE の NMHDR")?;
            // ページが他の番号を答えれば別のページへ移る (測っていない)。
            if result != 0 {
                return Err(unsupported(API, Comctl32Case::SheetNotify));
            }
            user32(ctx, "ShowWindow", vec![frame.page, SW_SHOW], Stage::Shown { frame })
        }
        Stage::Shown { frame } => match frame.after {
            After::Switching { closing } => user32(ctx, "ShowWindow", vec![closing.page, 0], switching::Stage::Covered { frame }),
            After::Opening | After::Applying { .. } => choose(ctx, frame),
        },
        Stage::Chosen { frame } => user32(ctx, "SendMessageA", vec![result, WM_GETDLGCODE, 0, 0], Stage::Coded { frame, control: result }),
        Stage::Coded { frame, control } => {
            let header = block_of(ctx, API, &[frame.hwnd, 0, PSN_QUERYINITIALFOCUS, control].map(u32::to_le_bytes).concat())?;
            user32(ctx, "SendMessageA", vec![frame.page, WM_NOTIFY, 0, header], Stage::Queried { frame, control, header })
        }
        Stage::Queried { frame, control, header } => {
            ctx.heap_return(header, "PSN_QUERYINITIALFOCUS の PSHNOTIFY")?;
            // ページがフォーカスの行き先を選び直す形は測っていない。
            if result != 0 {
                return Err(unsupported(API, Comctl32Case::SheetNotify));
            }
            user32(ctx, "SetFocus", vec![control], Stage::Held { frame, control })
        }
        Stage::Held { frame, control } => user32(ctx, "SendMessageA", vec![control, WM_GETDLGCODE, 0, 0], Stage::Recoded { frame, control }),
        Stage::Recoded { frame, control } => {
            // 押しボタンでない行き先の既定の扱いは測っていない。
            if result & DLGC_UNDEFPUSHBUTTON != 0 {
                return user32(ctx, "GetDlgCtrlID", vec![control], Stage::Numbered { frame });
            }
            if result & DLGC_DEFPUSHBUTTON == 0 {
                return Err(unsupported(API, Comctl32Case::SheetNotify));
            }
            // 既定のままのボタンへ戻る時は、シートの既定を OK へ戻す (guest/sheettabs.golden)。
            let stage = settled(frame.after);
            user32(ctx, "SendMessageA", vec![frame.hwnd, DM_SETDEFID, IDOK, 0], stage)
        }
        Stage::Numbered { frame } => {
            let stage = settled(frame.after);
            user32(ctx, "SendMessageA", vec![frame.page, DM_SETDEFID, result, 0], stage)
        }
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Defaulted => Ok(Reply::Return(0)),
    }
}

/// 今のページの初期フォーカスの候補を GetNextDlgTabItem で探す。
pub(super) fn choose(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame) -> Result<Reply, End> {
    user32(ctx, "GetNextDlgTabItem", vec![frame.page, 0, 0], Stage::Chosen { frame })
}

/// 既定のボタンを置いた後に続ける段。
pub(super) const fn settled(after: After) -> super::Stage {
    match after {
        After::Opening => super::Stage::Activation(Stage::Defaulted),
        After::Applying { closing } => super::Stage::Apply(apply::Stage::Reactivated { closing }),
        After::Switching { closing } => super::Stage::Switching(switching::Stage::Switched { closing }),
    }
}

/// 今のページに PSN_SETACTIVE を送る。
///
/// # 契約
/// - 拒む: NMHDR のブロックを取れなければ `End`
/// - 後: PSN_SETACTIVE の SendMessageA @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn activate(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame) -> Result<Reply, End> {
    // 隠れたボタンへの SetFocus は ERROR_INVALID_HANDLE を残すが、PSN_SETACTIVE の時の最後のエラーは 0 (guest/sheetpage.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    let header = block_of(ctx, API, &[frame.hwnd, 0, PSN_SETACTIVE, 0].map(u32::to_le_bytes).concat())?;
    user32(ctx, "SendMessageA", vec![frame.page, WM_NOTIFY, 0, header], Stage::Selected { frame, header })
}
