//! ウィザードの戻る・次へ・完了と、PSM_SETWIZBUTTONS のボタンの状態。

use sake_save::Save;

use super::messages::DM_SETDEFID;
use super::{Asked, Closing, Export, Notice, Procedure, Sheets, Switch, Told, call, closing, done, open_of, refused, switching, value};
use crate::cases::Comctl32Case;
use crate::sheet::wizard::{self, BACK_ID, FINISH_ID, NEXT_ID};

/// 進む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Way {
    /// 戻る。
    Back,
    /// 次へ。
    Forward,
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSN_WIZBACK か PSN_WIZNEXT が戻った。
    Stepped { closing: Closing, way: Way },
    /// 完了の前に今のページを使えなくした。
    Disabled { closing: Closing },
    /// PSN_WIZFINISH が戻った。
    Finishing { closing: Closing },
    /// 進まずにとどまるシートの PSHNOTIFY を返した。
    Stayed,
    /// `step` 番目のボタンの GetDlgItem が戻った。
    Found { hwnd: u32, flags: u32, step: u32 },
    /// `step` 番目のボタンの状態を置いた。
    Set { hwnd: u32, flags: u32, step: u32 },
    /// 既定にするボタンの GetDlgItem が戻った。
    Choosing { hwnd: u32, flags: u32 },
    /// 既定にするボタンへ焦点を置いた。
    Focused { hwnd: u32, flags: u32 },
    /// DM_SETDEFID が戻った。
    Defaulted,
}

/// ページが答える「とどまる」(-1)。
const STAY: u32 = u32::MAX;

/// PSM_SETWIZBUTTONS(`flags`)。
///
/// # 契約
/// - 拒む: [`wizard::buttons`] の拒む旗
/// - 後: 戻るのボタンの GetDlgItem @test(sake::guests sheetwizard::the_default_host_matches_windows)
pub(super) fn set_buttons(hwnd: u32, flags: u32) -> Procedure {
    step(hwnd, flags, 0)
}

/// ボタンの状態。
fn state_of(flags: u32) -> Result<wizard::Buttons, sake_winapi::step::Halt> {
    wizard::buttons(flags).ok_or_else(|| refused(Comctl32Case::SheetMessage))
}

/// `step` 番目に触るボタンの番号と、呼ぶ関数と値。使えるかを三つ置いた後、次へと完了を見せ隠しする。
fn change(flags: u32, step: u32) -> Result<Option<(u32, Export, u32)>, sake_winapi::step::Halt> {
    let state = state_of(flags)?;
    let [back, next, finish] = state.enabled.map(u32::from);
    let show = |seen: bool| if seen { super::messages::SW_SHOW } else { 0 };
    Ok(match step {
        0 => Some((BACK_ID, Export::Enable, back)),
        1 => Some((NEXT_ID, Export::Enable, next)),
        2 => Some((FINISH_ID, Export::Enable, finish)),
        3 => Some((NEXT_ID, Export::Show, show(!state.finishing))),
        4 => Some((FINISH_ID, Export::Show, show(state.finishing))),
        _ => None,
    })
}

/// `step` 番目のボタンを探す。終わりなら既定にするボタンを探す。
fn step(hwnd: u32, flags: u32, step: u32) -> Procedure {
    match change(flags, step)? {
        Some((id, ..)) => call(Export::Item, vec![hwnd, id], Stage::Found { hwnd, flags, step }),
        None => call(Export::Item, vec![hwnd, state_of(flags)?.chosen], Stage::Choosing { hwnd, flags }),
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
        Stage::Finishing { closing } => {
            // ページが閉じさせない形は測っていない。
            closing::accepted(result)?;
            closing::finish(closing, 1)
        }
        Stage::Found { hwnd, flags, step } => {
            let (_, export, given) = change(flags, step)?.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
            call(export, vec![result, given], Stage::Set { hwnd, flags, step })
        }
        Stage::Set { hwnd, flags, step: at } => step(hwnd, flags, at.saturating_add(1)),
        Stage::Choosing { hwnd, flags } => call(Export::Focus, vec![result], Stage::Focused { hwnd, flags }),
        Stage::Focused { hwnd, flags } => call(Export::Send, vec![hwnd, DM_SETDEFID, state_of(flags)?.chosen, 0], Stage::Defaulted),
        Stage::Defaulted | Stage::Stayed => done(0),
    }
}

/// ページが `answer` を答えた後、`way` の向きの隣のページへ移る。
///
/// # 契約
/// - 拒む: 0 と -1 の他の答え (ひな形の番号のページへ移る形) と、隣の無いページ
/// - 後: PSN_KILLACTIVE の送信か、とどまるシートの PSHNOTIFY の返却 @test(sake::guests sheetwizard::the_default_host_matches_windows)
fn stepped(state: &mut Sheets<'_>, closing: Closing, way: Way, answer: u32) -> Procedure {
    if answer == STAY {
        return super::give_back(vec![(closing.header, "ウィザードの PSHNOTIFY")], Stage::Stayed);
    }
    closing::accepted(answer)?;
    let pages = &open_of(state.sheets, closing.hwnd)?.pages;
    let current = pages.iter().position(|page| page.window == closing.page);
    let next = current.and_then(|found| match way {
        Way::Back => found.checked_sub(1),
        Way::Forward => found.checked_add(1).filter(|&next| next < pages.len()),
    });
    let index = next.and_then(|found| u32::try_from(found).ok()).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    let switch = Switch { closing, index, answer: Asked::Button };
    closing::tell(state, Vec::new(), closing, Notice::KillActive, switching::Stage::Deselecting { switch })
}
