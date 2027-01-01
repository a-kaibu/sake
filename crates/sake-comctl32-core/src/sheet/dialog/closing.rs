//! シートを閉じる (OK・Cancel): 今のページと全てのページへの PSN の知らせと、ページの解放。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Argument;

use super::messages::{WM_ENABLE, WM_NOTIFY};
use super::{
    Asked, Closing, Export, Next, Notice, Procedure, Returns, Sheets, Switch, Target, Told, Way, allocate, apply, bytes_of, call, call_after, created_before, created_from, done, give_back, mismatched, open_of, refused, stepping, switching, value, words,
};
use crate::cases::Comctl32Case;
use crate::sheet::calls::{Pages, forget, release_call};

/// 閉じ始める理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Intent {
    /// OK。
    Accept,
    /// Cancel。
    Cancel,
    /// 適用。
    Apply,
    /// ページの切り替え。
    Switch(u32),
    /// ウィザードの戻る。
    Back,
    /// ウィザードの次へ。
    Next,
    /// ウィザードの完了。
    Finish,
    /// ヘルプのボタン。
    Help,
    /// 今のページ (番号) を消す。
    Remove(u32),
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSHNOTIFY のブロックを取った。
    Headed { hwnd: u32, page: u32, intent: Intent },
    /// DialogBoxIndirectParam が戻った。`block` は枠のひな形、`cookie` は WM_INITDIALOG へ渡した欄。
    Closed { block: u32, cookie: u32, owned: u32, templates: u32 },
    /// PSN_KILLACTIVE が戻った。
    Leaving { closing: Closing },
    /// PSN_APPLY が戻った。`index` は知らせたページの番号。
    Applying { closing: Closing, index: u32 },
    /// 適用の後の知らせ (-211) が戻った。
    Applied { closing: Closing, index: u32 },
    /// PSN_HELP が戻った。`header` は PSHNOTIFY。
    Helped { header: u32 },
    /// sakeuser32 の FinishDialog が戻った。
    Ended,
    /// 閉じたシート `hwnd` のページの PSPCB_RELEASE が戻った。`result` は DialogBoxIndirectParam の答え、`left` はまだ解いていない前の方のページの数。
    Releasing { page: u32, result: u32, hwnd: u32, left: u32, owned: u32 },
    /// 消したページの PSPCB_RELEASE が戻った。
    Dropped { page: u32 },
    /// 全てのページを解いた。
    Released { result: u32 },
    /// PSN_QUERYCANCEL が戻った。
    Cancelling { closing: Closing },
    /// PSN_RESET が戻った。`index` は知らせたページの番号。
    Reset { closing: Closing, index: u32 },
}

/// ページが 0 (続ける) の他を答えれば拒む。
///
/// # 契約
/// - 拒む: 0 でない答え
/// - 後: 0 なら続ける @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn accepted(result: u32) -> Result<(), sake_winapi::step::Halt> {
    if result == 0 { Ok(()) } else { Err(refused(Comctl32Case::SheetNotify)) }
}

/// 開いているシート `hwnd` に知らせを送り始める。PSHNOTIFY のブロックを取る。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: ブロックを取る @test(sake::guests sheetone::the_default_host_matches_windows)
pub(super) fn begin(state: &Sheets<'_>, hwnd: u32, intent: Intent) -> Procedure {
    let page = open_of(state.sheets, hwnd)?.page;
    allocate(Vec::new(), vec![0; 16], Stage::Headed { hwnd, page, intent })
}

/// 閉じるシートの今のページに知らせ `notice` を送る。`free` のブロックを先に返す。
///
/// # 契約
/// - 拒む: PSHNOTIFY を書けない
/// - 後: SendMessageA @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn tell(state: &mut Sheets<'_>, free: Returns, closing: Closing, notice: Notice, next: impl Into<Next>) -> Procedure {
    let header = bytes_of(&[closing.hwnd, 0, notice.code(), notice.lparam()]);
    state.guest.write(Va::new(closing.header), &header).map_err(|_| refused(Comctl32Case::OutOfHeap))?;
    call_after(free, Target::Export(Export::Send), vec![closing.page, WM_NOTIFY, 0, closing.header], next.into())
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    // 答えの値の無い頼みの後: 全てのブロックを返した所と、呼び返しの無いページのブロックを返した所。
    if let Stage::Released { result } = stage {
        return done(result);
    }
    // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON と WM_COMMAND の答えも 0 (guest/sheetone.golden の answered)。
    if stage == Stage::Ended {
        return done(0);
    }
    if let (Stage::Releasing { page, result, hwnd, left, owned }, Told::Done) = (stage, &reply) {
        let free = released(state, page)?;
        return release(state, free, Listing { hwnd, left, owned }, result);
    }
    if let (Stage::Dropped { page }, _) = (stage, &reply) {
        let free = released(state, page)?;
        return give_back(free, Stage::Ended);
    }
    let result = value(reply)?;
    match stage {
        Stage::Headed { hwnd, page, intent } => headed(state, Closing { hwnd, page, header: result }, intent),
        Stage::Closed { block, cookie, owned, templates } => {
            let [hwnd] = words::<1>(&mut state.guest, cookie)?;
            let pages = &open_of(state.sheets, hwnd)?.pages;
            let mut free: Returns = pages.iter().filter(|page| page.copied).map(|page| (page.template, "プロパティシートのひな形の写しのブロック")).collect();
            free.extend([(block, "プロパティシートの枠のブロック"), (cookie, "プロパティシートの枠のブロック"), (templates, "プロパティシートのひな形の並びのブロック")]);
            let left = u32::try_from(pages.len()).map_err(|_| refused(Comctl32Case::SheetPages))?;
            release(state, free, Listing { hwnd, left, owned }, result)
        }
        Stage::Releasing { page, result, hwnd, left, owned } => {
            let free = released(state, page)?;
            release(state, free, Listing { hwnd, left, owned }, result)
        }
        Stage::Leaving { closing } => {
            accepted(result)?;
            apply_from(state, closing, 0)
        }
        Stage::Applying { closing, index } => {
            accepted(result)?;
            apply_from(state, closing, index.saturating_add(1))
        }
        Stage::Applied { closing, index } => applied_before(state, closing, index),
        Stage::Cancelling { closing } => {
            accepted(result)?;
            reset_from(state, closing, 0)
        }
        Stage::Reset { closing, index } => reset_from(state, closing, index.saturating_add(1)),
        // PSN_HELP の答えは見ず、WM_COMMAND の答えは 0 (guest/sheethelp.golden の answered)。
        Stage::Helped { header } => give_back(vec![(header, "PSN_HELP の PSHNOTIFY")], Stage::Ended),
        Stage::Released { .. } | Stage::Dropped { .. } | Stage::Ended => Err(mismatched()),
    }
}

/// PSHNOTIFY のブロックが取れたので、理由の始めの知らせを送る。
///
/// # 契約
/// - 後: SendMessageA @test(sake::guests sheetone::the_default_host_matches_windows) @test(sake::guests sheetcancel::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
fn headed(state: &mut Sheets<'_>, closing: Closing, intent: Intent) -> Procedure {
    let free = Vec::new();
    match intent {
        Intent::Accept => tell(state, free, closing, Notice::KillActive, Stage::Leaving { closing }),
        Intent::Cancel => tell(state, free, closing, Notice::QueryCancel, Stage::Cancelling { closing }),
        Intent::Apply => tell(state, free, closing, Notice::KillActive, apply::Stage::Checking { closing }),
        Intent::Help => tell(state, free, closing, Notice::Help, Stage::Helped { header: closing.header }),
        Intent::Remove(index) => {
            // 切り替える先と消したページは、PSN_KILLACTIVE の後で決める。
            let switch = Switch { closing, index, answer: Asked::Removal { handle: 0, template: 0 } };
            tell(state, free, closing, Notice::KillActive, switching::Stage::Deselecting { switch })
        }
        Intent::Switch(index) => tell(state, free, closing, Notice::KillActive, switching::Stage::Deselecting { switch: Switch { closing, index, answer: Asked::Selection } }),
        Intent::Back => tell(state, free, closing, Notice::WizardBack, stepping::Stage::Stepped { closing, way: Way::Back }),
        Intent::Next => tell(state, free, closing, Notice::WizardNext, stepping::Stage::Stepped { closing, way: Way::Forward }),
        // 完了の知らせの前に、今のページへ WM_ENABLE の FALSE を送る。WM_CANCELMODE は来ない (guest/sheetwizard.golden)。
        Intent::Finish => call(Export::Send, vec![closing.page, WM_ENABLE, 0, 0], stepping::Stage::Disabled { closing }),
    }
}

/// 写しが `copy` のページの `PSPCB_RELEASE` を呼ぶ。呼び返しの無いページは呼ばずに `next` へ進む。
///
/// # 契約
/// - 拒む: [`release_call`] の拒むもの
/// - 後: 呼び返し @test(sake::guests sheetone::the_default_host_matches_windows)
pub(super) fn release_page(state: &mut Sheets<'_>, free: Returns, copy: u32, next: Stage) -> Procedure {
    let Some(invoke) = release_call(Pages { guest: state.guest.reborrow(), pages: state.pages }, copy)? else {
        return give_back(free, next);
    };
    let args = invoke.args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Ok(value),
        Argument::LongPtr(_) | Argument::Double(_) | Argument::Block(_) => Err(mismatched()),
    });
    call_after(free, Target::Guest(invoke.target), args.collect::<Result<_, _>>()?, next.into())
}

/// `PSPCB_RELEASE` の呼び返しが戻った後の、ページ `page` の片付け。返すブロックを後ろから並べる。
///
/// # 契約
/// - 拒む: [`forget`] の拒むもの
/// - 後: 写しと文字列のブロック @test(sake::guests sheetone::the_default_host_matches_windows)
fn released(state: &mut Sheets<'_>, page: u32) -> Result<Returns, sake_winapi::step::Halt> {
    let blocks = forget(Pages { guest: state.guest.reborrow(), pages: state.pages }, page)?;
    Ok(blocks.into_iter().rev().map(|block| (block, "プロパティシートのページのブロック")).collect())
}

/// 解いていないページの並び。
#[derive(Clone, Copy)]
struct Listing {
    /// 閉じたシート。
    hwnd: u32,
    /// 始めからの、まだ解いていないページの数。
    left: u32,
    /// 解き終えたら返す並びのブロック。無ければ 0。
    owned: u32,
}

/// 返す並びのブロック (無ければ何も無い)。
fn listed(owned: u32) -> Option<(u32, &'static str)> {
    (owned != 0).then_some((owned, "プロパティシートのページの並びのブロック"))
}

/// ページを後ろから順に解く。残りが無くなれば、シートの覚えを捨てて PropertySheetA が `result` を返す。
///
/// # 契約
/// - 拒む: 開いていないシートと、知らないページ
/// - 後: PSPCB_RELEASE の呼び返しか、戻り値 @test(sake::guests sheettabs::the_default_host_matches_windows)
fn release(state: &mut Sheets<'_>, mut free: Returns, Listing { hwnd, left, owned }: Listing, result: u32) -> Procedure {
    let Some(index) = left.checked_sub(1) else {
        state.sheets.remove(&hwnd);
        free.extend(listed(owned));
        return give_back(free, Stage::Released { result });
    };
    let copy = open_of(state.sheets, hwnd)?.pages.get(sake_num::host_len(index)).ok_or_else(|| refused(Comctl32Case::SheetPages))?.copy;
    let page = copy.wrapping_sub(super::PAGE_HEAD);
    release_page(state, free, copy, Stage::Releasing { page, result, hwnd, left: index, owned })
}

/// `from` 番目からの作ったページに順に PSN_APPLY を送る。送り終えれば後ろから -211 を送る。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: SendMessageA @test(sake::guests sheettabs::the_default_host_matches_windows)
fn apply_from(state: &mut Sheets<'_>, closing: Closing, from: u32) -> Procedure {
    let open = open_of(state.sheets, closing.hwnd)?;
    let Some((index, page)) = created_from(open, from) else {
        let end = u32::try_from(open.pages.len()).map_err(|_| refused(Comctl32Case::SheetPages))?;
        return applied_before(state, closing, end);
    };
    let closing = Closing { page, ..closing };
    tell(state, Vec::new(), closing, Notice::Apply, Stage::Applying { closing, index })
}

/// `end` 番目より前の作ったページに後ろから順に -211 を送る。送り終えればシートを 1 で終える。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: SendMessageA か FinishDialog @test(sake::guests sheettabs::the_default_host_matches_windows)
fn applied_before(state: &mut Sheets<'_>, closing: Closing, end: u32) -> Procedure {
    let Some((index, page)) = created_before(open_of(state.sheets, closing.hwnd)?, end) else {
        return finish(state, closing, 1);
    };
    let closing = Closing { page, ..closing };
    tell(state, Vec::new(), closing, Notice::Applied, Stage::Applied { closing, index })
}

/// `from` 番目からの作ったページに順に PSN_RESET を送る。送り終えればシートを終える (適用していれば 1)。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: SendMessageA か FinishDialog @test(sake::guests sheettabs::the_default_host_matches_windows)
fn reset_from(state: &mut Sheets<'_>, closing: Closing, from: u32) -> Procedure {
    let open = open_of(state.sheets, closing.hwnd)?;
    let Some((index, page)) = created_from(open, from) else {
        let applied = u32::from(open.applied);
        return finish(state, closing, applied);
    };
    let closing = Closing { page, ..closing };
    tell(state, Vec::new(), closing, Notice::Reset, Stage::Reset { closing, index })
}

/// 閉じるシートの知らせを終えて、ダイアログを `result` で終える。
///
/// # 契約
/// - 後: sakeuser32 の FinishDialog @test(sake::guests sheetcancel::the_default_host_matches_windows)
pub(super) fn finish(state: &Sheets<'_>, closing: Closing, result: u32) -> Procedure {
    // 再起動が求められたシートは、変えた (0 でない) 答えの代わりにその番号を答える (guest/sheetmsg.golden の restart)。
    let restart = open_of(state.sheets, closing.hwnd)?.restart;
    let result = if result != 0 && restart != 0 { restart } else { result };
    // 開いたシートの覚えは WM_DESTROY で捨てる (閉じる間の非活性の知らせは今のページへ送る)。
    let free = vec![(closing.header, "閉じるシートの PSHNOTIFY")];
    call_after(free, Target::Export(Export::FinishDialog), vec![closing.hwnd, result], Stage::Ended.into())
}
