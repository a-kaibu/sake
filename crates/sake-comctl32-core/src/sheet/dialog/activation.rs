//! ページを有効にする: PSN_SETACTIVE、表示、初期フォーカスと既定のボタン。

use sake_winapi::error::WinError;
use sake_save::Save;
use sake_winapi::step::Step;

use super::messages::{DLGC_DEFPUSHBUTTON, DLGC_UNDEFPUSHBUTTON, DM_SETDEFID, IDHELP, IDOK, PSN_QUERYINITIALFOCUS, PSP_HASHELP, PSN_SETACTIVE, SW_SHOW, WM_GETDLGCODE, WM_NOTIFY};
use super::{After, Export, Frame, Next, Procedure, Request, Returns, Sheets, Target, Told, allocate, apply, bytes_of, call, call_after, done, mismatched, paging, refused, switching, value, open_of, page_fields};
use crate::cases::Comctl32Case;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 返すブロックを返して、最後のエラーを 0 にする。
    Clearing { frame: Frame },
    /// 最後のエラーを 0 にした。
    Cleared { frame: Frame },
    /// PSN_SETACTIVE の NMHDR のブロックを取った。
    Headed { frame: Frame },
    /// PSN_SETACTIVE が戻った。`header` は NMHDR。
    Selected { frame: Frame, header: u32 },
    /// ページを ShowWindow した。
    Shown { frame: Frame },
    /// 初期フォーカスの候補の GetNextDlgTabItem が戻った。
    Chosen { frame: Frame },
    /// 候補の WM_GETDLGCODE が戻った。
    Coded { frame: Frame, control: u32 },
    /// PSN_QUERYINITIALFOCUS の PSHNOTIFY のブロックを取った。
    Asking { frame: Frame, control: u32 },
    /// PSN_QUERYINITIALFOCUS が戻った。`header` は PSHNOTIFY。
    Queried { frame: Frame, control: u32, header: u32 },
    /// 候補へ SetFocus した。
    Held { frame: Frame, control: u32 },
    /// フォーカスの移った後の WM_GETDLGCODE が戻った。
    Recoded { frame: Frame, control: u32 },
    /// 候補の GetDlgCtrlID が戻った。
    Numbered { frame: Frame },
    /// ページへの DM_SETDEFID が戻った。
    Defaulted,
    /// ウィザードの題名の SetWindowText が戻った。
    Retitled { frame: Frame },
    /// ヘルプのボタンの GetDlgItem が戻った。
    Helping { frame: Frame },
    /// ヘルプのボタンの EnableWindow が戻った。
    Helped { frame: Frame },
    /// 今のページへ WM_ACTIVATE を送った。
    Forwarded,
}

/// 今のページに PSN_SETACTIVE を送る。`free` のブロックを先に返す。
///
/// # 契約
/// - 後: ブロックを返す @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn activate(free: Returns, frame: Frame) -> Procedure {
    super::give_back(free, Stage::Clearing { frame })
}

/// 今のページの初期フォーカスの候補を GetNextDlgTabItem で探す。
///
/// # 契約
/// - 後: GetNextDlgTabItem の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn choose(frame: Frame) -> Procedure {
    call(Export::NextTabItem, vec![frame.page, 0, 0], Stage::Chosen { frame })
}

/// 既定のボタンを置いた後に続ける段。
fn settled(after: After) -> Next {
    match after {
        After::Opening => Stage::Defaulted.into(),
        After::Applying { closing } => apply::Stage::Reactivated { closing }.into(),
        After::Switching { closing, answer } => switching::Stage::Switched { closing, answer }.into(),
    }
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    match (stage, reply) {
        // 隠れたボタンへの SetFocus は ERROR_INVALID_HANDLE を残すが、PSN_SETACTIVE の時の最後のエラーは 0 (guest/sheetpage.golden)。
        (Stage::Clearing { frame }, Told::Done) => Ok(Step::Ask(Request::SetError(WinError::SUCCESS), Stage::Cleared { frame }.into())),
        (Stage::Cleared { frame }, Told::Done) => allocate(Vec::new(), bytes_of(&[frame.hwnd, 0, PSN_SETACTIVE, 0]), Stage::Headed { frame }),
        (Stage::Clearing { .. } | Stage::Cleared { .. }, Told::Value(_)) => Err(mismatched()),
        // ヘルプのボタンは、今のページに PSP_HASHELP があるときだけ使える (guest/sheethelp.golden)。
        (Stage::Helping { frame }, reply) => {
            let button = value(reply)?;
            let enabled = u32::from(helps(state, frame)?);
            call(Export::Enable, vec![button, enabled], Stage::Helped { frame })
        }
        // ウィザードの題名は今のページの題名 (guest/sheetwizard.golden)。
        (Stage::Selected { frame, header }, reply) if frame.sheet.wizard() => {
            // ページが他の番号を答えれば別のページへ移る (測っていない)。
            if value(reply)? != 0 {
                return Err(refused(Comctl32Case::SheetNotify));
            }
            let index = open_of(state.sheets, frame.hwnd)?.pages.iter().position(|page| page.window == frame.page).and_then(|found| u32::try_from(found).ok()).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
            let (title, wide) = paging::title(state, frame.sheet, index)?;
            let free = vec![(header, "PSN_SETACTIVE の NMHDR")];
            call_after(free, Target::Export(Export::SetWindowText { wide }), vec![frame.hwnd, title], Stage::Retitled { frame }.into())
        }
        (stage, reply) => answered(stage, value(reply)?),
    }
}

/// 今のページに PSP_HASHELP があるか。
///
/// # 契約
/// - 拒む: 開いていないシートと、無いページ
/// - 後: ページの旗の PSP_HASHELP @test(sake::guests sheethelp::the_default_host_matches_windows)
fn helps(state: &mut Sheets<'_>, frame: Frame) -> Result<bool, sake_winapi::step::Halt> {
    let copy = open_of(state.sheets, frame.hwnd)?.pages.iter().find(|page| page.window == frame.page).map(|page| page.copy).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    let [_, flags, ..] = page_fields(&mut state.guest, copy)?;
    Ok(flags & PSP_HASHELP != 0)
}

/// ヘルプのボタンがあれば使えるかを合わせてから、ページを見せる。
fn shown(free: Returns, frame: Frame) -> Procedure {
    if frame.sheet.help {
        return call_after(free, Target::Export(Export::Item), vec![frame.hwnd, IDHELP], Stage::Helping { frame }.into());
    }
    call_after(free, Target::Export(Export::Show), vec![frame.page, SW_SHOW], Stage::Shown { frame }.into())
}

/// 値を返す呼び出しの後の段。
///
/// # 契約
/// - 拒む: ページの切り替えの答え、フォーカスの行き先の選び直し、押しボタンでない行き先
/// - 後: 次の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
fn answered(stage: Stage, result: u32) -> Procedure {
    let unmeasured = || refused(Comctl32Case::SheetNotify);
    match stage {
        Stage::Clearing { .. } | Stage::Cleared { .. } | Stage::Helping { .. } => Err(mismatched()),
        Stage::Headed { frame } => call(Export::Send, vec![frame.page, WM_NOTIFY, 0, result], Stage::Selected { frame, header: result }),
        Stage::Selected { frame, header } => {
            // ページが他の番号を答えれば別のページへ移る (測っていない)。
            if result != 0 {
                return Err(unmeasured());
            }
            let free = vec![(header, "PSN_SETACTIVE の NMHDR")];
            shown(free, frame)
        }
        Stage::Retitled { frame } => shown(Vec::new(), frame),
        Stage::Helped { frame } => call(Export::Show, vec![frame.page, SW_SHOW], Stage::Shown { frame }),
        Stage::Shown { frame } => match frame.after {
            After::Switching { closing, .. } => call(Export::Show, vec![closing.page, 0], switching::Stage::Covered { frame }),
            After::Opening | After::Applying { .. } => choose(frame),
        },
        Stage::Chosen { frame } => call(Export::Send, vec![result, WM_GETDLGCODE, 0, 0], Stage::Coded { frame, control: result }),
        Stage::Coded { frame, control } => allocate(Vec::new(), bytes_of(&[frame.hwnd, 0, PSN_QUERYINITIALFOCUS, control]), Stage::Asking { frame, control }),
        Stage::Asking { frame, control } => call(Export::Send, vec![frame.page, WM_NOTIFY, 0, result], Stage::Queried { frame, control, header: result }),
        Stage::Queried { frame, control, header } => {
            // ページがフォーカスの行き先を選び直す形は測っていない。
            if result != 0 {
                return Err(unmeasured());
            }
            let free = vec![(header, "PSN_QUERYINITIALFOCUS の PSHNOTIFY")];
            call_after(free, Target::Export(Export::Focus), vec![control], Stage::Held { frame, control }.into())
        }
        Stage::Held { frame, control } => call(Export::Send, vec![control, WM_GETDLGCODE, 0, 0], Stage::Recoded { frame, control }),
        Stage::Recoded { frame, control } => {
            // 押しボタンでない行き先の既定の扱いは測っていない。
            if result & DLGC_UNDEFPUSHBUTTON != 0 {
                return call(Export::ControlId, vec![control], Stage::Numbered { frame });
            }
            if result & DLGC_DEFPUSHBUTTON == 0 {
                return Err(unmeasured());
            }
            // 既定のままのボタンへ戻る時は、シートの既定を OK へ戻す (guest/sheettabs.golden)。
            call(Export::Send, vec![frame.hwnd, DM_SETDEFID, IDOK, 0], settled(frame.after))
        }
        Stage::Numbered { frame } => call(Export::Send, vec![frame.page, DM_SETDEFID, result, 0], settled(frame.after)),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Defaulted | Stage::Forwarded => done(0),
    }
}
