//! ページの切り替え (PSM_SETCURSEL) と、切り替えの後の描き直し。

use sake_save::Save;

use super::messages::{DWLP_MSGRESULT, PSP_USECALLBACK, PSPCB_CREATE, SWP_NOMOVE, SWP_NOSIZE, TCM_SETCURSEL, WM_NCPAINT};
use super::{
    After, Asked, Closing, Export, Frame, Procedure, Sheet, Sheets, Slot, Switch, Target, Told, activation, apply, call, call_after, closing, done, guest_call, open_of, page_fields, paging, placing, refused, value,
};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, template};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 切り替えの前のページの PSN_KILLACTIVE が戻った。
    Deselecting { switch: Switch },
    /// 切り替えのタブの GetDlgItem が戻った。
    Tab { switch: Switch },
    /// TCM_SETCURSEL が戻った。
    Selecting { switch: Switch },
    /// 初めて見せるページの PSPCB_CREATE が戻った。
    Permitted { switch: Switch },
    /// 初めて見せるページを CreateDialogIndirectParam が作った。
    Added { switch: Switch },
    /// 切り替える先のページを SetWindowPos で置いて一番上にした。
    Fronted { frame: Frame },
    /// 前のページを ShowWindow で隠した。
    Covered { frame: Frame },
    /// 切り替えの後の既定のボタンの DM_SETDEFID が戻った。
    Switched { closing: Closing, answer: Asked },
    /// 隠したページへの WM_NCPAINT が戻った。
    Framed,
    /// シートの消去を求め直した。
    Exposed { frame: Frame },
}

/// シートの `index` 番目のページ。
fn slot(sheets: &Sheets<'_>, hwnd: u32, index: u32) -> Result<Option<Slot>, sake_winapi::step::Halt> {
    Ok(open_of(sheets.sheets, hwnd)?.pages.get(sake_num::host_len(index)).copied())
}

/// PSM_SETCURSEL(`index`): 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートと、今のページと無いページの番号
/// - 後: PSN_KILLACTIVE の PSHNOTIFY を置き始める @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn switch(state: &Sheets<'_>, hwnd: u32, index: u32) -> Procedure {
    let page = open_of(state.sheets, hwnd)?.page;
    if slot(state, hwnd, index)?.is_none_or(|found| found.window == page) {
        return Err(refused(Comctl32Case::SheetMessage));
    }
    closing::begin(state, hwnd, closing::Intent::Switch(index))
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    let pages = || refused(Comctl32Case::SheetPages);
    match stage {
        Stage::Deselecting { switch } => {
            closing::accepted(result)?;
            let free = vec![(switch.closing.header, "切り替えの PSHNOTIFY")];
            call_after(free, Target::Export(Export::Item), vec![switch.closing.hwnd, template::TAB_ID], Stage::Tab { switch }.into())
        }
        Stage::Tab { switch } => {
            if let Some(open) = state.sheets.get_mut(&switch.closing.hwnd) {
                open.switching = true;
            }
            call(Export::Send, vec![result, TCM_SETCURSEL, switch.index, 0], Stage::Selecting { switch })
        }
        Stage::Selecting { switch } => {
            let next = slot(state, switch.closing.hwnd, switch.index)?.ok_or_else(pages)?;
            if next.window != 0 {
                return front(state, switch, next.window, false);
            }
            let [_, flags, _, _, _, _, _, _, callback, _] = page_fields(&mut state.guest, next.copy)?;
            if flags & PSP_USECALLBACK == 0 {
                return create_shown(state, switch, next.copy);
            }
            guest_call(callback, vec![0, PSPCB_CREATE, next.copy], Stage::Permitted { switch })
        }
        Stage::Permitted { switch } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            let next = slot(state, switch.closing.hwnd, switch.index)?.ok_or_else(pages)?;
            create_shown(state, switch, next.copy)
        }
        Stage::Added { switch } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            if let Some(open) = state.sheets.get_mut(&switch.closing.hwnd)
                && let Some(page) = open.pages.get_mut(sake_num::host_len(switch.index))
            {
                page.window = result;
            }
            front(state, switch, result, true)
        }
        Stage::Fronted { frame } => {
            if let Some(open) = state.sheets.get_mut(&frame.hwnd) {
                open.page = frame.page;
                open.shown = Some(Frame { after: After::Opening, ..frame });
            }
            activation::activate(Vec::new(), frame)
        }
        Stage::Covered { frame } => {
            if let (Some(open), After::Switching { closing, .. }) = (state.sheets.get_mut(&frame.hwnd), frame.after) {
                open.switching = false;
                open.hidden = closing.page;
            }
            // 見せ隠しの間に 0 と答えた消去は、次のシートの WM_PAINT でもう一度届く (guest/sheettabs.golden の erased 1)。
            call(Export::EraseAgain, vec![frame.hwnd], Stage::Exposed { frame })
        }
        Stage::Exposed { frame } => activation::choose(frame),
        // PSM_SETCURSEL の答えは TRUE。
        Stage::Switched { closing, answer: Asked::Selection } => call(Export::SetLong, vec![closing.hwnd, DWLP_MSGRESULT, 1], apply::Stage::Answered),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        // ウィザードの戻る・次への切り替えの答えも 0。
        Stage::Framed | Stage::Switched { answer: Asked::Button, .. } => done(0),
    }
}

/// 写しが `copy` の切り替える先のページを作る。
fn create_shown(state: &mut Sheets<'_>, switch: Switch, copy: u32) -> Procedure {
    let shown = open_of(state.sheets, switch.closing.hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    paging::create_page(state, Sheet { page: copy, ..shown.sheet }, switch.closing.hwnd, switch.index, Stage::Added { switch })
}

/// 切り替える先のページのウィンドウ `window` を置いて一番上にする。`first` は作ったばかりか。
///
/// # 契約
/// - 拒む: 開き終えていないシート
/// - 後: SetWindowPos の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
fn front(state: &Sheets<'_>, switch: Switch, window: u32, first: bool) -> Procedure {
    let shown = open_of(state.sheets, switch.closing.hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let frame = Frame { page: window, after: After::Switching { closing: switch.closing, answer: switch.answer }, ..shown };
    let args = if first {
        let area = placing::moves(frame)
            .iter()
            .find_map(|next| match (next.target, next.act) {
                (layout::Target::Page, layout::Act::Raise(area)) => Some(area),
                (layout::Target::Page | layout::Target::Sheet | layout::Target::Item(_), layout::Act::Put(_) | layout::Act::Hide | layout::Act::Raise(_)) => None,
            })
            .ok_or_else(|| refused(Comctl32Case::SheetPages))?;
        let [x, y, width, height] = [area.x, area.y, area.size.width, area.size.height].map(i32::cast_unsigned);
        vec![window, 0, x, y, width, height, 0]
    } else {
        vec![window, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE]
    };
    call(Export::Position, args, Stage::Fronted { frame })
}

/// シート `hwnd` の WM_PAINT: 切り替えで隠したページがあれば WM_NCPAINT を送る。描画は DefDlgProc に任せる。
///
/// # 契約
/// - 後: SendMessageA か FALSE @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn uncovered(state: &mut Sheets<'_>, hwnd: u32) -> Procedure {
    let Some(open) = state.sheets.get_mut(&hwnd) else { return done(0) };
    let page = std::mem::take(&mut open.hidden);
    if page == 0 {
        return done(0);
    }
    call(Export::Send, vec![page, WM_NCPAINT, 1, 0], Stage::Framed)
}
