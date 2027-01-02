//! ページを有効にする: PSN_SETACTIVE、表示、初期フォーカスと既定のボタン。

use sake_winapi::error::WinError;
use sake_save::Save;
use sake_winapi::step::Step;

use super::super::redirect::{Direction, Skipping};
use super::super::wizard::{BACK_ID, NEXT_ID};
use super::messages::{DLGC_DEFPUSHBUTTON, DLGC_UNDEFPUSHBUTTON, DM_SETDEFID, IDHELP, IDOK, PSN_QUERYINITIALFOCUS, PSP_HASHELP, PSN_SETACTIVE, SW_SHOW, WM_GETDLGCODE, WM_NOTIFY};
use super::premature;
use super::{After, Asked, Export, Frame, Next, Procedure, Request, Returns, Sheets, Target, Told, Turn, allocate, apply, bytes_of, call, call_after, done, mismatched, paging, refused, switching, value, open_of, page_fields, templates_of};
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
    /// ページの答えた行き先がページの部品かの IsChild が戻った。`control` は候補。
    Offered { frame: Frame, control: u32, offered: u32 },
    /// 適用の後に別のページを答えたページを隠した。
    Hidden { turn: Turn },
    /// 候補へ SetFocus した。
    Held { frame: Frame, control: u32 },
    /// フォーカスの移った後の WM_GETDLGCODE が戻った。
    Recoded { frame: Frame, control: u32 },
    /// 候補の GetDlgCtrlID が戻った。
    Numbered { frame: Frame },
    /// 開く間のページへの DM_SETDEFID が戻った。
    Defaulted { hwnd: u32 },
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

/// 切り替えの前のページをそのまま見せる切り替えか。
const fn stays(frame: Frame) -> bool {
    matches!(frame.after, After::Switching { closing, .. } if closing.page == frame.page)
}

/// 既定のままのボタンへ戻る時の、シートの既定のボタン。ウィザードの戻る・次へで前のページをそのまま見せる時は押されたボタン
/// (guest/sheetactive.golden の wizard skip last と wizard named)、他は OK。
const fn home(frame: Frame) -> u32 {
    match frame.after {
        After::Switching { closing, answer: Asked::Back } if closing.page == frame.page => BACK_ID,
        After::Switching { closing, answer: Asked::Next } if closing.page == frame.page => NEXT_ID,
        After::Opening | After::Applying { .. } | After::Switching { .. } => IDOK,
    }
}

/// 既定のボタンを置いた後に続ける段。
fn settled(frame: Frame) -> Next {
    match frame.after {
        After::Opening => Stage::Defaulted { hwnd: frame.hwnd }.into(),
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
        // 切り替えの前のページをそのまま見せる時は、隠すページが無い。
        (Stage::Shown { frame }, Told::Value(_)) if stays(frame) => switching::covered(state, frame),
        (Stage::Selected { frame, header }, reply) => selected(state, frame, header, value(reply)?),
        (Stage::Hidden { turn }, Told::Value(_)) => Ok(switching::turned(Vec::new(), turn)),
        // 開いて始めのページを見せた後に、PSP_PREMATURE のページを作る (guest/sheetref.golden の premature)。
        (Stage::Defaulted { hwnd }, Told::Value(_)) => premature::next(state, hwnd, 0),
        (stage, reply) => answered(stage, value(reply)?),
    }
}

/// PSN_SETACTIVE が `result` を答えた後: 別のページを指せばそこへ移り、他は今のページを見せる。`header` は NMHDR。
///
/// # 契約
/// - 拒む: [`redirected`] の拒む形
/// - 後: 次の呼び出し @test(sake::guests sheetactive::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
fn selected(state: &mut Sheets<'_>, frame: Frame, header: u32, result: u32) -> Procedure {
    let free = vec![(header, "PSN_SETACTIVE の NMHDR")];
    if let Some(turn) = redirected(state, frame, result)? {
        // 適用の後の見せ直しは、今のページを先に隠す (guest/sheetactive.golden の apply skip)。
        if matches!(frame.after, After::Applying { .. }) {
            return call_after(free, Target::Export(Export::Show), vec![frame.page, 0], Stage::Hidden { turn }.into());
        }
        return Ok(switching::turned(free, turn));
    }
    // ウィザードの題名は今のページの題名 (guest/sheetwizard.golden)。
    if frame.sheet.wizard() {
        let index = open_of(state.sheets, frame.hwnd)?.pages.iter().position(|page| page.window == frame.page).and_then(|found| u32::try_from(found).ok()).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
        let shown = open_of(state.sheets, frame.hwnd)?.pages.get(sake_num::host_len(index)).copied().ok_or_else(|| refused(Comctl32Case::SheetPages))?;
        let (title, wide) = paging::title_of(state, frame.sheet.wide, shown.copy, shown.template)?;
        return call_after(free, Target::Export(Export::SetWindowText { wide }), vec![frame.hwnd, title], Stage::Retitled { frame }.into());
    }
    shown(free, frame)
}

/// PSN_SETACTIVE に `answer` を答えたページの代わりに見せるページ。0 と、指すページの無い答えはそのページを見せる。
///
/// # 契約
/// - 拒む: 開いていないシート、読めないページ、答えたページ自身を指す答え
/// - 後: 見せる先 @test(sake::guests sheetactive::the_default_host_matches_windows)
fn redirected(state: &mut Sheets<'_>, frame: Frame, answer: u32) -> Result<Option<Turn>, sake_winapi::step::Halt> {
    if answer == 0 {
        return Ok(None);
    }
    let lost = || refused(Comctl32Case::SheetPages);
    let pages = open_of(state.sheets, frame.hwnd)?.pages.clone();
    let position = |window: u32| pages.iter().position(|page| page.window == window).ok_or_else(lost);
    let (fallback, direction) = match frame.after {
        After::Opening => (0, Direction::Forward),
        After::Switching { closing, answer } => (position(closing.page)?, match answer {
            Asked::Back => Direction::Back,
            Asked::Next | Asked::Selection | Asked::Missing | Asked::Removal { .. } => Direction::Forward,
        }),
        After::Applying { .. } => (position(frame.page)?, Direction::Forward),
    };
    let templates = templates_of(&mut state.guest, &pages)?;
    let asked = position(frame.page)?;
    let Some(found) = (Skipping { answer, asked, fallback, direction, templates: &templates }).target() else { return Ok(None) };
    // 自身を指す答えは Windows で測っていない。
    if found == asked {
        return Err(refused(Comctl32Case::SheetNotify));
    }
    let index = u32::try_from(found).map_err(|_| lost())?;
    Ok(Some(Turn { hwnd: frame.hwnd, index, after: frame.after }))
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
/// - 拒む: 押しボタンでない行き先
/// - 後: 次の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
fn answered(stage: Stage, result: u32) -> Procedure {
    let unmeasured = || refused(Comctl32Case::SheetNotify);
    match stage {
        Stage::Clearing { .. } | Stage::Cleared { .. } | Stage::Helping { .. } | Stage::Selected { .. } | Stage::Hidden { .. } | Stage::Defaulted { .. } => Err(mismatched()),
        Stage::Headed { frame } => call(Export::Send, vec![frame.page, WM_NOTIFY, 0, result], Stage::Selected { frame, header: result }),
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
            let free = vec![(header, "PSN_QUERYINITIALFOCUS の PSHNOTIFY")];
            // ページが行き先を答えれば、そのページの部品のときだけそこへ焦点を置く (guest/sheetactive.golden の chosen focus と outside focus)。
            if result != 0 {
                return call_after(free, Target::Export(Export::IsChild), vec![frame.page, result], Stage::Offered { frame, control, offered: result }.into());
            }
            call_after(free, Target::Export(Export::Focus), vec![control], Stage::Held { frame, control }.into())
        }
        Stage::Offered { frame, control, offered } => {
            let target = if result == 0 { control } else { offered };
            call(Export::Focus, vec![target], Stage::Held { frame, control })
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
            call(Export::Send, vec![frame.hwnd, DM_SETDEFID, home(frame), 0], settled(frame))
        }
        Stage::Numbered { frame } => call(Export::Send, vec![frame.page, DM_SETDEFID, result, 0], settled(frame)),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Forwarded => done(0),
    }
}
