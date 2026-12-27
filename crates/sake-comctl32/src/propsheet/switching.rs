//! ページの切り替え (PSM_SETCURSEL) と、切り替えの後の描き直し。

use super::*;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 切り替えの前のページの PSN_KILLACTIVE が戻った。
    #[save(1)]
    Deselecting {
        #[save(1)]
        switch: Switch,
    },
    /// 切り替えのタブの GetDlgItem が戻った。
    #[save(2)]
    Tab {
        #[save(1)]
        switch: Switch,
    },
    /// TCM_SETCURSEL が戻った。
    #[save(3)]
    Selecting {
        #[save(1)]
        switch: Switch,
    },
    /// 初めて見せるページの PSPCB_CREATE が戻った。
    #[save(4)]
    Permitted {
        #[save(1)]
        switch: Switch,
    },
    /// 初めて見せるページを CreateDialogIndirectParamA が作った。
    #[save(5)]
    Added {
        #[save(1)]
        switch: Switch,
    },
    /// 切り替える先のページを SetWindowPos で置いて一番上にした。
    #[save(6)]
    Fronted {
        #[save(1)]
        frame: Frame,
    },
    /// 前のページを ShowWindow で隠した。
    #[save(7)]
    Covered {
        #[save(1)]
        frame: Frame,
    },
    /// 切り替えの後の既定のボタンの DM_SETDEFID が戻った。
    #[save(8)]
    Switched {
        #[save(1)]
        closing: Closing,
    },
    /// 隠したページへの WM_NCPAINT が戻った。
    #[save(9)]
    Framed,
    /// シートの消去を求め直した。
    #[save(10)]
    Exposed {
        #[save(1)]
        frame: Frame,
    },
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Deselecting { switch } => {
            accepted(result)?;
            ctx.heap_return(switch.closing.header, "切り替えの PSHNOTIFY")?;
            user32(ctx, "GetDlgItem", vec![switch.closing.hwnd, template::TAB_ID], Stage::Tab { switch })
        }
        Stage::Tab { switch } => {
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&switch.closing.hwnd) {
                open.switching = true;
            }
            user32(ctx, "SendMessageA", vec![result, TCM_SETCURSEL, switch.index, 0], Stage::Selecting { switch })
        }
        Stage::Selecting { switch } => {
            let open = open_of(ctx, switch.closing.hwnd)?;
            let next = slot(&open, switch.index).ok_or(unsupported(API, Comctl32Case::SheetPages))?;
            if next.window != 0 {
                return front(ctx, switch, next.window, false);
            }
            let [_, _, _, _, _, _, _, _, callback, _] = page_fields(ctx, next.copy)?;
            Ok(call(callback, vec![0, PSPCB_CREATE, next.copy], Stage::Permitted { switch }))
        }
        Stage::Permitted { switch } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            let open = open_of(ctx, switch.closing.hwnd)?;
            let next = slot(&open, switch.index).ok_or(unsupported(API, Comctl32Case::SheetPages))?;
            let shown = open.shown.ok_or(unsupported(API, Comctl32Case::SheetMessage))?;
            create_page(ctx, Sheet { page: next.copy, ..shown.sheet }, switch.closing.hwnd, Stage::Added { switch })
        }
        Stage::Added { switch } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&switch.closing.hwnd)
                && let Some(page) = open.pages.get_mut(sake::guest::host_len(switch.index))
            {
                page.window = result;
            }
            front(ctx, switch, result, true)
        }
        Stage::Fronted { frame } => {
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&frame.hwnd) {
                open.page = frame.page;
                open.shown = Some(Frame { after: After::Opening, ..frame });
            }
            activate(ctx, frame)
        }
        Stage::Covered { frame } => {
            if let (Some(open), After::Switching { closing }) = (ctx.dll_mut().sheets.get_mut(&frame.hwnd), frame.after) {
                open.switching = false;
                open.hidden = closing.page;
            }
            // 見せ隠しの間に 0 と答えた消去は、次のシートの WM_PAINT でもう一度届く (guest/sheettabs.golden の erased 1)。
            let target = ctx.whole().0.api_gate(Dll::Sakeuser32, "EraseAgain")?;
            Ok(call(target, vec![frame.hwnd], Stage::Exposed { frame }))
        }
        Stage::Exposed { frame } => choose(ctx, frame),
        // PSM_SETCURSEL の答えは TRUE。
        Stage::Switched { closing } => user32(ctx, "SetWindowLongA", vec![closing.hwnd, DWLP_MSGRESULT, TRUE], apply::Stage::Answered),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Framed => Ok(Reply::Return(0)),
    }
}

/// PSM_SETCURSEL(`index`): 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートと、今のページと無いページの番号は `End`
/// - 後: PSN_KILLACTIVE の SendMessageA @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn switch(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32) -> Result<Reply, End> {
    let open = open_of(ctx, hwnd)?;
    if slot(&open, index).is_none_or(|found| found.window == open.page) {
        return Err(unsupported(API, Comctl32Case::SheetMessage));
    }
    let switch = Switch { closing: closing(ctx, hwnd)?, index };
    tell(ctx, switch.closing, Notice::KillActive, Stage::Deselecting { switch })
}

/// シートの `index` 番目のページ。
pub(super) fn slot(open: &Open, index: u32) -> Option<Slot> {
    open.pages.get(sake::guest::host_len(index)).copied()
}

/// 切り替える先のページのウィンドウ `window` を置いて一番上にする。`first` は作ったばかりか。
///
/// # 契約
/// - 拒む: 開き終えていないシートは `End`
/// - 後: SetWindowPos の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn front(ctx: &mut Ctx<'_, '_, Comctl32>, switch: Switch, window: u32, first: bool) -> Result<Reply, End> {
    let shown = open_of(ctx, switch.closing.hwnd)?.shown.ok_or(unsupported(API, Comctl32Case::SheetMessage))?;
    let frame = Frame { page: window, after: After::Switching { closing: switch.closing }, ..shown };
    let args = if first {
        let area = layout::moves(&plan(frame.template), frame.window)
            .iter()
            .find_map(|next| match (next.target, next.act) {
                (layout::Target::Page, layout::Act::Raise(area)) => Some(area),
                _ => None,
            })
            .ok_or(unsupported(API, Comctl32Case::SheetPages))?;
        let [x, y, width, height] = [area.x, area.y, area.size.width, area.size.height].map(i32::cast_unsigned);
        vec![window, 0, x, y, width, height, 0]
    } else {
        vec![window, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE]
    };
    user32(ctx, "SetWindowPos", args, Stage::Fronted { frame })
}

/// シート `hwnd` の WM_PAINT: 切り替えで隠したページがあれば WM_NCPAINT を送る。描画は DefDlgProc に任せる。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: SendMessageA か FALSE @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn uncovered(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let Some(open) = ctx.dll_mut().sheets.get_mut(&hwnd) else { return Ok(Reply::Return(0)) };
    let page = std::mem::take(&mut open.hidden);
    if page == 0 {
        return Ok(Reply::Return(0));
    }
    user32(ctx, "SendMessageA", vec![page, WM_NCPAINT, 1, 0], Stage::Framed)
}
