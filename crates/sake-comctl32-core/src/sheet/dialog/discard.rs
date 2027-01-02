//! PSPCB_CREATE が 0 を返したページを除く (guest/sheetrefused.golden)。

use sake_save::Save;
use sake_winapi::step::{Halt, Step};

use super::{
    Export, Next, Open, Procedure, Request, Returns, Sheet, Sheets, Slot, Target, Told, Turn, After, Asked, closing, open_of, opening, pagelist, paging, refused, switching, value,
};
use crate::cases::Comctl32Case;

/// 除いた後に続けること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Resume {
    /// 開く間: 残りの先頭のページから開き直す。
    Start { sheet: Sheet, hwnd: u32 },
    /// 切り替え: 番号 0 のページへ切り替える。
    Switch(Turn),
    /// 残りの先頭も作れない: シートを 0 で終える。
    Close { hwnd: u32 },
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 除くページのタブの見出しを消した。`template` は返すひな形の写し (写しでなければ 0)。
    Untabbed { copy: u32, template: u32, resume: Resume },
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 読めないページ
/// - 後: PSPCB_RELEASE の呼び返し @test(sake::guests sheetrefused::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    value(reply)?;
    let Stage::Untabbed { copy, template, resume } = stage;
    let free: Returns = (template != 0).then_some((template, "除いたページのひな形の写しのブロック")).into_iter().collect();
    closing::release_page(state, free, copy, closing::Stage::Discarded { page: copy.wrapping_sub(super::PAGE_HEAD), resume })
}

/// 除いたページを解いた後、`free` を返して `resume` を続ける。
pub(super) fn resume(free: Returns, resume: Resume) -> Procedure {
    Ok(match resume {
        Resume::Start { sheet, hwnd } => Step::Ask(Request::Free(free), opening::Stage::Retried { sheet, hwnd }.into()),
        Resume::Switch(turn) => switching::turned(free, turn),
        Resume::Close { hwnd } => Step::Ask(Request::Call { free, target: Target::Export(Export::FinishDialog), args: vec![hwnd, 0] }, closing::Stage::Ended.into()),
    })
}

/// 開く時の始めのページが作れない。一度目は除いて残りの先頭を開き、二度目はシートを 0 で終える。
///
/// # 契約
/// - 拒む: ウィザード、モードレス、ページが二つより少ないシート (測っていない)
/// - 後: タブの見出しの削除 @test(sake::guests sheetrefused::the_default_host_matches_windows)
pub(super) fn start(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32) -> Procedure {
    if sheet.wizard() || super::modeless::Held::of(&sheet).is_some() || sheet.pages < 2 {
        return Err(refused(Comctl32Case::SheetRefusedPage));
    }
    let lost = || refused(Comctl32Case::SheetPages);
    let mut all = paging::slots(state, sheet)?;
    if sheet.dropped.is_some() {
        // 残りの先頭も作れない。終わるシートの残りのページは、閉じる時に後ろから解く。
        let failed = (!all.is_empty()).then(|| all.remove(0)).ok_or_else(lost)?;
        state.sheets.insert(hwnd, Open::closing(all, sheet.images));
        return untab(hwnd, 0, failed, Resume::Close { hwnd });
    }
    let index = sheet.start;
    let failed = *all.get(sake_num::host_len(index)).ok_or_else(lost)?;
    let sheet = Sheet { dropped: Some(index), start: 0, ..sheet };
    let first = *all.get(sake_num::host_len(sheet.first())).ok_or_else(lost)?;
    let sheet = Sheet { page: first.copy, ..sheet };
    untab(hwnd, index, failed, Resume::Start { sheet, hwnd })
}

/// 切り替える先のページ `turn.index` が作れない。除いて番号 0 のページへ切り替える。
///
/// # 契約
/// - 拒む: PSM_SETCURSEL の他の切り替えと、最後の一つのページ (測っていない)
/// - 後: タブの見出しの削除 @test(sake::guests sheetrefused::the_default_host_matches_windows)
pub(super) fn switched(state: &mut Sheets<'_>, turn: Turn) -> Procedure {
    let selection = matches!(turn.after, After::Switching { answer: Asked::Selection, .. });
    let open = open_of(state.sheets, turn.hwnd)?;
    let wizard = open.shown.is_none_or(|frame| frame.sheet.wizard());
    if !selection || wizard || open.modeless.is_some() || open.pages.len() < 2 {
        return Err(refused(Comctl32Case::SheetRefusedPage));
    }
    let open = state.sheets.get_mut(&turn.hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let at = sake_num::host_len(turn.index);
    let failed = *open.pages.get(at).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    open.pages.remove(at);
    if turn.index < open.active {
        open.active = open.active.saturating_sub(1);
    }
    untab(turn.hwnd, turn.index, failed, Resume::Switch(Turn { index: 0, ..turn }))
}

/// タブの `index` 番目の見出しを消して、ページ `failed` を解く。
fn untab(hwnd: u32, index: u32, failed: Slot, resume: Resume) -> Procedure {
    pagelist::delete_tab(hwnd, index, Stage::Untabbed { copy: failed.copy, template: pagelist::freed(failed), resume }.into())
}
