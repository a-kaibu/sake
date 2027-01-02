//! ウィザードの戻る・次へ・完了と、PSM_SETWIZBUTTONS のボタンの状態。

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use super::messages::{DM_SETDEFID, SW_SHOW, WM_ENABLE};
use super::{Asked, Closing, Export, Notice, Procedure, Sheets, Switch, Told, call, closing, done, open_of, refused, switching, templates_of, value};
use crate::cases::Comctl32Case;
use crate::sheet::redirect::Way;
use crate::sheet::wizard::{self, BACK_ID, FINISH_ID, NEXT_ID};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSN_WIZBACK か PSN_WIZNEXT が戻った。
    Stepped { closing: Closing, way: Way },
    /// 完了の前に今のページへ WM_ENABLE の FALSE を送った。
    Disabled { closing: Closing },
    /// PSN_WIZFINISH が戻った。
    Finishing { closing: Closing },
    /// 閉じさせないページを使えるように戻した。
    Kept { closing: Closing },
    /// 進まずにとどまるシートの PSHNOTIFY を返した。
    Stayed,
    /// 完了の文字の前の GetFocus が戻った。
    Asked { hwnd: u32, text: u32, encoding: Encoding },
    /// 焦点のある部品の GetDlgCtrlID が戻った。
    Identified { hwnd: u32, text: u32, encoding: Encoding },
    /// `step` 番目のボタンの GetDlgItem が戻った。
    Found { hwnd: u32, plan: Plan, step: u32 },
    /// `step` 番目のボタンの状態を置いた。
    Set { hwnd: u32, plan: Plan, step: u32 },
    /// `step` 番目の、既定にするボタンへ焦点を置いた。
    Focused { hwnd: u32, plan: Plan, step: u32 },
}

/// ページが完了を閉じさせない答え (TRUE)。
const REFUSE: u32 = 1;
/// ページが答える「とどまる」(-1)。
const STAY: u32 = u32::MAX;

/// ボタンを置き直す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Plan {
    /// PSM_SETWIZBUTTONS の旗。
    Flags(u32),
    /// PSM_SETFINISHTEXT の文字。`refocus` は隠すボタン (戻るか次へ) が焦点を持っていたか。
    Finish { text: u32, encoding: Encoding, refocus: bool },
}

/// PSM_SETWIZBUTTONS と PSM_SETFINISHTEXT。
///
/// # 契約
/// - 拒む: [`wizard::buttons`] の拒む旗
/// - 後: 戻るのボタンの GetDlgItem @test(sake::guests sheetwizard::the_default_host_matches_windows) @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn set_buttons(hwnd: u32, plan: Plan) -> Procedure {
    step(hwnd, plan, 0)
}

/// PSM_SETFINISHTEXT(`text`): 焦点のある部品を問う。
///
/// # 契約
/// - 後: GetFocus @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn set_finish_text(hwnd: u32, text: u32, encoding: Encoding) -> Procedure {
    call(Export::FocusedWindow, Vec::new(), Stage::Asked { hwnd, text, encoding })
}

/// ボタン一つへの操作。
#[derive(Clone, Copy)]
struct Change {
    /// ボタンの番号。
    id: u32,
    /// すること。
    act: Act,
}

/// ボタンにすること。
#[derive(Clone, Copy)]
enum Act {
    /// 使えるかを置く。
    Enable(u32),
    /// 見せ隠しする。
    Show(u32),
    /// 文字を置く。
    Name { text: u32, encoding: Encoding },
    /// 焦点を置いて既定にする。
    Choose,
    /// 焦点を動かさずに既定にする。
    Default,
}

/// `plan` の操作の順。旗は、ボタンの使えるか (完了は旗があるときだけ)、出すボタン、隠すボタン、焦点を置くボタンの順。使えなくしたボタンは
/// 焦点を失うだけで、焦点を持つ使えるボタンを隠すと焦点はシートへ移り、シートがページの最初の部品へ渡す (guest/sheetwizard.golden の
/// ページの WM_CTLCOLORBTN)。完了の文字は、戻ると次へを隠し、文字を置いた完了を出して既定にする
/// (guest/sheetmsg.golden の finish text)。焦点を
/// ページの部品が持っていれば焦点は動かさない (finish after next)。戻るの使えるかは変えない (finish with back)。
fn changes(plan: Plan) -> Result<Vec<Change>, sake_winapi::step::Halt> {
    match plan {
        Plan::Flags(flags) => {
            let state = wizard::buttons(flags).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
            let (shown, hidden) = if state.finishing { (FINISH_ID, NEXT_ID) } else { (NEXT_ID, FINISH_ID) };
            let usable = [BACK_ID, NEXT_ID].into_iter().zip(state.enabled).chain(state.finish.map(|finish| (FINISH_ID, finish)));
            let mut out: Vec<Change> = usable.map(|(id, usable)| Change { id, act: Act::Enable(u32::from(usable)) }).collect();
            out.extend([Change { id: shown, act: Act::Show(SW_SHOW) }, Change { id: hidden, act: Act::Show(0) }, Change { id: state.chosen, act: Act::Choose }]);
            Ok(out)
        }
        Plan::Finish { text, encoding, refocus } => Ok(vec![
            Change { id: BACK_ID, act: Act::Show(0) },
            Change { id: NEXT_ID, act: Act::Show(0) },
            Change { id: FINISH_ID, act: Act::Name { text, encoding } },
            Change { id: FINISH_ID, act: Act::Show(SW_SHOW) },
            Change { id: FINISH_ID, act: if refocus { Act::Choose } else { Act::Default } },
        ]),
    }
}

/// `step` 番目の操作。
fn change(plan: Plan, step: u32) -> Result<Option<Change>, sake_winapi::step::Halt> {
    Ok(changes(plan)?.get(sake_num::host_len(step)).copied())
}

/// `step` 番目の操作のボタンを探す。終わりなら 0 を答える。
fn step(hwnd: u32, plan: Plan, step: u32) -> Procedure {
    match change(plan, step)? {
        Some(next) => call(Export::Item, vec![hwnd, next.id], Stage::Found { hwnd, plan, step }),
        None => done(0),
    }
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetwizard::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    if stage == Stage::Stayed {
        return done(0);
    }
    let result = value(reply)?;
    match stage {
        Stage::Stepped { closing, way } => stepped(state, closing, way, result),
        Stage::Disabled { closing } => closing::tell(state, Vec::new(), closing, Notice::WizardFinish, Stage::Finishing { closing }),
        Stage::Finishing { closing } if result == REFUSE => {
            // 閉じさせないページは使えるように戻す (guest/sheetwizard.golden の finish refused)。
            call(Export::Send, vec![closing.page, WM_ENABLE, 1, 0], Stage::Kept { closing })
        }
        Stage::Finishing { closing } => {
            // 0 と TRUE の他の答え (焦点を置くウィンドウ) は測っていない。
            closing::accepted(result)?;
            closing::finish(state, closing, 1)
        }
        Stage::Kept { closing } => super::give_back(vec![(closing.header, "ウィザードの PSHNOTIFY")], Stage::Stayed),
        Stage::Asked { hwnd, text, encoding } => {
            if result == 0 {
                return step(hwnd, Plan::Finish { text, encoding, refocus: false }, 0);
            }
            call(Export::ControlId, vec![result], Stage::Identified { hwnd, text, encoding })
        }
        Stage::Identified { hwnd, text, encoding } => step(hwnd, Plan::Finish { text, encoding, refocus: result == BACK_ID || result == NEXT_ID }, 0),
        Stage::Found { hwnd, plan, step } => {
            let next = change(plan, step)?.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
            match next.act {
                Act::Enable(usable) => call(Export::Enable, vec![result, usable], Stage::Set { hwnd, plan, step }),
                Act::Show(how) => call(Export::Show, vec![result, how], Stage::Set { hwnd, plan, step }),
                Act::Name { text, encoding } => call(Export::SetWindowText { encoding }, vec![result, text], Stage::Set { hwnd, plan, step }),
                Act::Choose => call(Export::Focus, vec![result], Stage::Focused { hwnd, plan, step }),
                Act::Default => call(Export::Send, vec![hwnd, DM_SETDEFID, next.id, 0], Stage::Set { hwnd, plan, step }),
            }
        }
        Stage::Set { hwnd, plan, step: at } => step(hwnd, plan, at.saturating_add(1)),
        Stage::Focused { hwnd, plan, step } => {
            let next = change(plan, step)?.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
            call(Export::Send, vec![hwnd, DM_SETDEFID, next.id, 0], Stage::Set { hwnd, plan, step })
        }
        Stage::Stayed => done(0),
    }
}

/// ページが `answer` を答えた後、`way` の向きの隣のページへ移る。
///
///
/// 0 は隣のページ、-1 はとどまり、他の答えは pszTemplate がその値のページ (無ければとどまる、guest/sheetactive.golden の jump)。
///
/// # 契約
/// - 拒む: 隣の無いページ
/// - 後: PSN_KILLACTIVE の送信か、とどまるシートの PSHNOTIFY の返却 @test(sake::guests sheetwizard::the_default_host_matches_windows) @test(sake::guests sheetactive::the_default_host_matches_windows)
fn stepped(state: &mut Sheets<'_>, closing: Closing, way: Way, answer: u32) -> Procedure {
    let stayed = || super::give_back(vec![(closing.header, "ウィザードの PSHNOTIFY")], Stage::Stayed);
    if answer == STAY {
        return stayed();
    }
    let pages = open_of(state.sheets, closing.hwnd)?.pages.clone();
    let current = pages.iter().position(|page| page.window == closing.page);
    let next = if answer == 0 {
        current.and_then(|found| match way {
            Way::Back => found.checked_sub(1),
            Way::Forward => found.checked_add(1).filter(|&next| next < pages.len()),
        })
    } else {
        let templates = templates_of(&mut state.guest, &pages)?;
        let Some(found) = templates.iter().position(|&template| template == answer) else { return stayed() };
        Some(found)
    };
    let index = next.and_then(|found| u32::try_from(found).ok()).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    let answer = match way {
        Way::Back => Asked::Back,
        Way::Forward => Asked::Next,
    };
    let switch = Switch { closing, index, answer };
    closing::tell(state, Vec::new(), closing, Notice::KillActive, switching::Stage::Deselecting { switch })
}
