//! PSP_PREMATURE のページを、開いた直後に前もって作る (guest/sheetref.golden)。作ったページは見せるまで置かない。

use sake_save::Save;

use super::messages::{PSP_PREMATURE, PSP_USECALLBACK, PSPCB_CREATE};
use super::{Procedure, Sheet, Sheets, Told, done, guest_call, open_of, page_fields, paging, refused, value};
use crate::cases::Comctl32Case;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// `index` 番目のページの PSPCB_CREATE が戻った。
    Permitted { hwnd: u32, index: u32 },
    /// `index` 番目のページを CreateDialogIndirectParam が作った。
    Added { hwnd: u32, index: u32 },
}

/// `from` 番目からの、まだ作っていない PSP_PREMATURE のページを作る。無ければ WM_INITDIALOG を終える。
///
/// # 契約
/// - 拒む: 開いていないシートと、読めないページ
/// - 後: PSPCB_CREATE かページの作成、無ければ 0 @test(sake::guests sheetref::the_default_host_matches_windows)
pub(super) fn next(state: &mut Sheets<'_>, hwnd: u32, from: u32) -> Procedure {
    let pages = open_of(state.sheets, hwnd)?.pages.clone();
    for (index, page) in (0_u32..).zip(pages) {
        if index < from || page.window != 0 {
            continue;
        }
        let [_, flags, _, _, _, _, _, _, callback, _] = page_fields(&mut state.guest, page.copy)?;
        if flags & PSP_PREMATURE == 0 {
            continue;
        }
        if flags & PSP_USECALLBACK == 0 {
            return create(state, hwnd, index);
        }
        return guest_call(callback, vec![0, PSPCB_CREATE, page.copy], Stage::Permitted { hwnd, index });
    }
    done(0)
}

/// `index` 番目のページを作る。
fn create(state: &mut Sheets<'_>, hwnd: u32, index: u32) -> Procedure {
    let open = open_of(state.sheets, hwnd)?;
    let lost = || refused(Comctl32Case::SheetPages);
    let page = *open.pages.get(sake_num::host_len(index)).ok_or_else(lost)?;
    let shown = open.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    paging::create_page(state, Sheet { page: page.copy, ..shown.sheet }, hwnd, page.template, Stage::Added { hwnd, index })
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 作れないページ
/// - 後: 次の呼び出し @test(sake::guests sheetref::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    if result == 0 {
        return Err(refused(Comctl32Case::SheetRefusedPage));
    }
    match stage {
        Stage::Permitted { hwnd, index } => create(state, hwnd, index),
        Stage::Added { hwnd, index } => {
            if let Some(open) = state.sheets.get_mut(&hwnd)
                && let Some(page) = open.pages.get_mut(sake_num::host_len(index))
            {
                page.window = result;
            }
            next(state, hwnd, index.saturating_add(1))
        }
    }
}
