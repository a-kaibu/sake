//! 適用と、開いたままのシートへの問い合わせ (PSM_CHANGED・PSM_GETCURRENTPAGEHWND)。

use sake_save::Save;

use super::messages::{APPLY_ID, BM_SETSTYLE, DM_SETDEFID, DWLP_MSGRESULT, IDOK, SWP_NOMOVE, SWP_NOSIZE};
use super::{Closing, Export, Notice, Procedure, Sheets, Target, Told, activation, call, call_after, closing, created_before, created_from, done, open_of, refused, value};
use super::{After, Frame};
use crate::cases::Comctl32Case;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 適用の PSN_KILLACTIVE が戻った。
    Checking { closing: Closing },
    /// 適用の PSN_APPLY が戻った。`index` は知らせたページの番号。
    Committing { closing: Closing, index: u32 },
    /// 適用の後、適用のボタンの GetDlgItem が戻った。
    Settling { closing: Closing },
    /// 適用のボタンを EnableWindow で使えなくした。
    Settled { closing: Closing },
    /// 適用の後のシートへの DM_SETDEFID が戻った。
    Redefaulted { closing: Closing },
    /// 適用の後の知らせ (-211) が戻った。`index` は知らせたページの番号。
    Kept { closing: Closing, index: u32 },
    /// PSHNOTIFY を返した。
    Returned,
    /// 再起動の求められたシートを FinishDialog で閉じた。`asked` は PSM_APPLY が頼んだか。
    Restarting { hwnd: u32, asked: bool },
    /// PSM_APPLY の適用を終えて PSHNOTIFY を返した。
    Accepted { hwnd: u32 },
    /// PSM_CHANGED の適用のボタンの GetDlgItem が戻った。
    Changing,
    /// 適用のボタンを EnableWindow で使えるようにした。
    Changed,
    /// PSM_GETCURRENTPAGEHWND の答えを SetWindowLongA で置いた。
    Answered,
    /// 適用の後の見せ直しで、ページへの DM_SETDEFID が戻った。
    Reactivated { closing: Closing },
    /// 適用の後、今のページを SetWindowPos で一番上にした。
    Raised { frame: Frame },
    /// 適用のボタンへの BM_SETSTYLE が戻った。
    Unstyled { closing: Closing, button: u32 },
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    if stage == Stage::Returned {
        return done(0);
    }
    if let Stage::Restarting { hwnd, asked } = stage {
        return if asked { call(Export::SetLong, vec![hwnd, DWLP_MSGRESULT, 1], Stage::Answered) } else { done(0) };
    }
    if let Stage::Accepted { hwnd } = stage {
        return call(Export::SetLong, vec![hwnd, DWLP_MSGRESULT, 1], Stage::Answered);
    }
    let result = value(reply)?;
    match stage {
        Stage::Checking { closing } => {
            closing::accepted(result)?;
            commit_from(state, closing, 0)
        }
        Stage::Committing { closing, index } => {
            closing::accepted(result)?;
            commit_from(state, closing, index.saturating_add(1))
        }
        // 使えなくする前に、既定のボタンの様式を外して描き直させる (guest/sheetapply.golden の適用のボタンの BM_SETSTYLE)。
        Stage::Settling { closing } => call(Export::Send, vec![result, BM_SETSTYLE, 0, 1], Stage::Unstyled { closing, button: result }),
        Stage::Unstyled { closing, button } => call(Export::Enable, vec![button, 0], Stage::Settled { closing }),
        Stage::Settled { closing } => call(Export::Send, vec![closing.hwnd, DM_SETDEFID, IDOK, 0], Stage::Redefaulted { closing }),
        Stage::Redefaulted { closing } => {
            // 適用の後は、開いた時と同じ順で今のページを見せ直す。
            let shown = open_of(state.sheets, closing.hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
            let frame = Frame { after: After::Applying { closing }, ..shown };
            call(Export::Position, vec![frame.page, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE], Stage::Raised { frame })
        }
        Stage::Raised { frame } => activation::activate(Vec::new(), frame),
        Stage::Kept { closing, index } => applied_before(state, closing, index),
        Stage::Changing => call(Export::Enable, vec![result, 1], Stage::Changed),
        Stage::Answered => done(1),
        Stage::Reactivated { closing } => {
            if state.sheets.get_mut(&closing.hwnd).is_some_and(|open| std::mem::take(&mut open.asked)) {
                return super::give_back(vec![(closing.header, "適用の PSHNOTIFY")], Stage::Accepted { hwnd: closing.hwnd });
            }
            let end = u32::try_from(open_of(state.sheets, closing.hwnd)?.pages.len()).map_err(|_| refused(Comctl32Case::SheetPages))?;
            applied_before(state, closing, end)
        }
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Changed | Stage::Returned | Stage::Accepted { .. } | Stage::Restarting { .. } => done(0),
    }
}

/// `from` 番目からの作ったページに順に適用の PSN_APPLY を送る。送り終えれば適用のボタンを探す (guest/sheetpages.golden の applied)。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: SendMessageA か GetDlgItem @test(sake::guests sheetpages::the_default_host_matches_windows)
pub(super) fn commit_from(state: &mut Sheets<'_>, closing: Closing, from: u32) -> Procedure {
    if let Some((index, page)) = created_from(open_of(state.sheets, closing.hwnd)?, from) {
        return closing::tell(state, Vec::new(), Closing { page, ..closing }, Notice::ApplyNow, Stage::Committing { closing, index });
    }
    if let Some(open) = state.sheets.get_mut(&closing.hwnd) {
        open.applied = true;
        for page in &mut open.pages {
            page.changed = false;
        }
    }
    let open = open_of(state.sheets, closing.hwnd)?;
    if open.restart != 0 {
        // 再起動の求められたシートは、適用したら見せ直さずに閉じる。適用のボタンは適用の後の知らせを送ってから、PSM_APPLY は送らずに閉じる
        // (guest/sheetmsg.golden の restart applied then cancelled と restart then apply button)。
        if !open.asked {
            let end = u32::try_from(open.pages.len()).map_err(|_| refused(Comctl32Case::SheetPages))?;
            return applied_before(state, closing, end);
        }
        return restarted(state, closing);
    }
    call(Export::Item, vec![closing.hwnd, APPLY_ID], Stage::Settling { closing })
}

/// 再起動の求められたシートを、その番号を答えにして閉じる。
fn restarted(state: &mut Sheets<'_>, closing: Closing) -> Procedure {
    let open = state.sheets.get_mut(&closing.hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let stage = Stage::Restarting { hwnd: closing.hwnd, asked: std::mem::take(&mut open.asked) };
    let free = vec![(closing.header, "適用の PSHNOTIFY")];
    call_after(free, Target::Export(Export::FinishDialog), vec![closing.hwnd, open.restart], stage.into())
}

/// `end` 番目より前の作ったページに後ろから順に適用の後の知らせ (-211) を送る。送り終えれば PSHNOTIFY を返し、再起動の求められた
/// シートは閉じる。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: SendMessageA か PSHNOTIFY の返却 @test(sake::guests sheetpages::the_default_host_matches_windows)
fn applied_before(state: &mut Sheets<'_>, closing: Closing, end: u32) -> Procedure {
    let Some((index, page)) = created_before(open_of(state.sheets, closing.hwnd)?, end) else {
        if open_of(state.sheets, closing.hwnd)?.restart != 0 {
            return restarted(state, closing);
        }
        return super::give_back(vec![(closing.header, "適用の PSHNOTIFY")], Stage::Returned);
    };
    closing::tell(state, Vec::new(), Closing { page, ..closing }, Notice::Applied, Stage::Kept { closing, index })
}

/// PSM_CHANGED(`page`): 適用のボタンを使えるようにする。
///
/// # 契約
/// - 拒む: 開いていないシートと、今のページの他の番号
/// - 後: 適用のボタンの GetDlgItem @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn changed(state: &mut Sheets<'_>, hwnd: u32, page: u32) -> Procedure {
    let open = state.sheets.get_mut(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    if open.page != page {
        return Err(refused(Comctl32Case::SheetMessage));
    }
    for found in open.pages.iter_mut().filter(|found| found.window == page) {
        found.changed = true;
    }
    call(Export::Item, vec![hwnd, APPLY_ID], Stage::Changing)
}

/// PSM_GETCURRENTPAGEHWND: 今のページをメッセージの答えに置く。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: DWLP_MSGRESULT への SetWindowLongA @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn current(state: &Sheets<'_>, hwnd: u32) -> Procedure {
    let page = open_of(state.sheets, hwnd)?.page;
    call(Export::SetLong, vec![hwnd, DWLP_MSGRESULT, page], Stage::Answered)
}

/// PSM_HWNDTOINDEX(`window`): ページのウィンドウの番号をメッセージの答えに置く。
///
/// # 契約
/// - 拒む: 開いていないシートと、ページでないウィンドウ
/// - 後: DWLP_MSGRESULT への SetWindowLongA @test(sake::guests sheetactive::the_default_host_matches_windows)
pub(super) fn index_of(state: &Sheets<'_>, hwnd: u32, window: u32) -> Procedure {
    let found = open_of(state.sheets, hwnd)?.pages.iter().position(|page| page.window == window);
    let index = found.and_then(|found| u32::try_from(found).ok()).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    call(Export::SetLong, vec![hwnd, DWLP_MSGRESULT, index], Stage::Answered)
}
