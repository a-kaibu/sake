//! ページの切り替え (PSM_SETCURSEL) と、切り替えの後の描き直し。

use sake_save::Save;
use sake_winapi::step::Step;

use super::messages::{DWLP_MSGRESULT, PSP_USECALLBACK, PSPCB_CREATE, SWP_NOMOVE, SWP_NOSIZE, TCM_SETCURSEL, WM_NCPAINT};
use super::{
    After, Asked, Closing, discard, Export, Frame, Next, Procedure, Request, Returns, Sheet, Sheets, Slot, Switch, Target, Told, Turn, activation, apply, call, closing, done, guest_call, open_of, page_fields, pagelist, paging, placing, refused, value,
};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, template};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 切り替えの前のページの PSN_KILLACTIVE が戻った。
    Deselecting { switch: Switch },
    /// 切り替えのタブの GetDlgItem が戻った。
    Tab { turn: Turn },
    /// TCM_SETCURSEL が戻った。
    Selecting { turn: Turn },
    /// 初めて見せるページの PSPCB_CREATE が戻った。
    Permitted { turn: Turn },
    /// 初めて見せるページを CreateDialogIndirectParam が作った。
    Added { turn: Turn },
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
/// - 拒む: 開いていないシート、今のページの番号、ウィザードの無いページの番号
/// - 後: PSN_KILLACTIVE の PSHNOTIFY を置き始める @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn switch(state: &Sheets<'_>, hwnd: u32, index: u32) -> Procedure {
    let open = open_of(state.sheets, hwnd)?;
    let page = open.page;
    let wizard = open.shown.is_none_or(|frame| frame.sheet.wizard());
    let found = slot(state, hwnd, index)?;
    if found.is_some_and(|found| found.window == page) || found.is_none() && wizard {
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
            if let Asked::Removal { .. } = switch.answer {
                return pagelist::delete_current(state, switch);
            }
            let Switch { closing, index, answer } = switch;
            let turn = Turn { hwnd: closing.hwnd, index, after: After::Switching { closing, answer } };
            Ok(turned(vec![(closing.header, "切り替えの PSHNOTIFY")], turn))
        }
        Stage::Tab { turn } => {
            // 開く間の選び直しは、見えないシートなので消去を止めない。
            if let Some(open) = state.sheets.get_mut(&turn.hwnd) {
                open.switching = matches!(turn.after, After::Switching { .. });
            }
            call(Export::Send, vec![result, TCM_SETCURSEL, turn.index, 0], Stage::Selecting { turn })
        }
        Stage::Selecting { turn } => {
            let Some(next) = slot(state, turn.hwnd, turn.index)? else { return stayed(state, turn) };
            if next.window != 0 {
                return front(state, turn, next.window, !next.placed);
            }
            let [_, flags, _, _, _, _, _, _, callback, _] = page_fields(&mut state.guest, next.copy)?;
            if flags & PSP_USECALLBACK == 0 {
                return create_shown(state, turn, next);
            }
            guest_call(callback, vec![0, PSPCB_CREATE, next.copy], Stage::Permitted { turn })
        }
        Stage::Permitted { turn } => {
            if result == 0 {
                return discard::switched(state, turn);
            }
            let next = slot(state, turn.hwnd, turn.index)?.ok_or_else(pages)?;
            create_shown(state, turn, next)
        }
        Stage::Added { turn } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            if let Some(open) = state.sheets.get_mut(&turn.hwnd)
                && let Some(page) = open.pages.get_mut(sake_num::host_len(turn.index))
            {
                page.window = result;
            }
            front(state, turn, result, true)
        }
        Stage::Fronted { frame } => {
            if let Some(open) = state.sheets.get_mut(&frame.hwnd) {
                open.page = frame.page;
                if let Some(page) = open.pages.iter_mut().find(|page| page.window == frame.page) {
                    page.placed = true;
                }
                open.shown = Some(Frame { after: After::Opening, ..frame });
                // 消した後に見せるページの番号は、削除の所で置いてある。
                if !matches!(frame.after, After::Switching { answer: Asked::Removal { .. }, .. })
                    && let Some(index) = open.pages.iter().position(|page| page.window == frame.page)
                {
                    open.active = u32::try_from(index).map_err(|_| refused(Comctl32Case::SheetPages))?;
                }
            }
            activation::activate(Vec::new(), frame)
        }
        Stage::Covered { frame } => covered(state, frame),
        Stage::Exposed { frame } => activation::choose(frame),
        Stage::Switched { closing, answer: Asked::Removal { handle, template } } => pagelist::destroy(state, closing.hwnd, closing.page, handle, template),
        Stage::Switched { closing, answer } => switched(closing, answer),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Framed => done(0),
    }
}

/// 無い番号を選んだ切り替え: タブの選び方は変わらず、今のページを見せ直す。
fn stayed(state: &Sheets<'_>, turn: Turn) -> Procedure {
    let After::Switching { closing, .. } = turn.after else { return Err(refused(Comctl32Case::SheetPages)) };
    let turn = Turn { after: After::Switching { closing, answer: Asked::Missing }, ..turn };
    front(state, turn, closing.page, false)
}

/// `free` のブロックを返してタブを探し、`turn` の番号のページを見せる先にする。
pub(super) fn turned(free: Returns, turn: Turn) -> Step<Request, Next> {
    Step::Ask(Request::Call { free, target: Target::Export(Export::Item), args: vec![turn.hwnd, template::TAB_ID] }, Stage::Tab { turn }.into())
}

/// 前のページを隠し終えた (隠すページが無い) 切り替え: 消去を求め直す。
///
/// # 契約
/// - 後: EraseAgain の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetactive::the_default_host_matches_windows)
pub(super) fn covered(state: &mut Sheets<'_>, frame: Frame) -> Procedure {
    if let (Some(open), After::Switching { closing, .. }) = (state.sheets.get_mut(&frame.hwnd), frame.after) {
        open.switching = false;
        // 消すページは隠して描き直させず、壊す。
        let removed = matches!(frame.after, After::Switching { answer: Asked::Removal { .. }, .. });
        open.hidden = if closing.page == frame.page || removed { 0 } else { closing.page };
    }
    // 見せ隠しの間に 0 と答えた消去は、次のシートの WM_PAINT でもう一度届く (guest/sheettabs.golden の erased 1)。
    call(Export::EraseAgain, vec![frame.hwnd], Stage::Exposed { frame })
}

/// 切り替える先のページ `page` を作る。
fn create_shown(state: &mut Sheets<'_>, turn: Turn, page: Slot) -> Procedure {
    let shown = open_of(state.sheets, turn.hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    paging::create_page(state, Sheet { page: page.copy, ..shown.sheet }, turn.hwnd, page.template, Stage::Added { turn })
}

/// 切り替える先のページのウィンドウ `window` を置いて一番上にする。`first` は作ったばかりか。
///
/// # 契約
/// - 拒む: 開き終えていないシート
/// - 後: SetWindowPos の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
fn front(state: &Sheets<'_>, turn: Turn, window: u32, first: bool) -> Procedure {
    let shown = open_of(state.sheets, turn.hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let frame = Frame { page: window, after: turn.after, ..shown };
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

/// 切り替えを頼んだものへの答え。PSM_SETCURSEL は TRUE、ウィザードの戻る・次へは 0。
///
/// # 契約
/// - 後: DWLP_MSGRESULT への SetWindowLongA か 0 @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
fn switched(closing: Closing, answer: Asked) -> Procedure {
    match answer {
        Asked::Selection => call(Export::SetLong, vec![closing.hwnd, DWLP_MSGRESULT, 1], apply::Stage::Answered),
        // 消したページは上で壊す。
        Asked::Missing | Asked::Back | Asked::Next | Asked::Removal { .. } => done(0),
    }
}
