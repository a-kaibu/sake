//! 閉じ始める理由の始めの知らせ。送り先は知らせる番号のページで、作っていないページなら送らずに先へ進む
//! (guest/sheetpagelist.golden の removed current と removed earlier)。

use super::closing::{Intent, Stage, apply_from, reset_from, tell};
use super::messages::WM_ENABLE;
use super::{Asked, Closing, Export, Notice, Procedure, Sheets, Switch, Turn, After, Way, apply, call, open_of, refused, stepping, switching};
use crate::cases::Comctl32Case;

/// PSHNOTIFY のブロックが取れたので、理由の始めの知らせを送る。
///
/// # 契約
/// - 後: SendMessageA @test(sake::guests sheetone::the_default_host_matches_windows) @test(sake::guests sheetcancel::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows) @test(sake::guests sheettabs::the_default_host_matches_windows)
pub(super) fn headed(state: &mut Sheets<'_>, closing: Closing, intent: Intent) -> Procedure {
    let open = open_of(state.sheets, closing.hwnd)?;
    let (target, current) = (open.notified(), open.page);
    let told = Closing { page: target, ..closing };
    let free = Vec::new();
    match intent {
        Intent::Accept if target == 0 => apply_from(state, closing, 0),
        Intent::Accept => tell(state, free, told, Notice::KillActive, Stage::Leaving { closing }),
        Intent::Cancel if target == 0 => reset_from(state, closing, 0),
        Intent::Cancel => tell(state, free, told, Notice::QueryCancel, Stage::Cancelling { closing }),
        Intent::Apply if target == 0 => apply::commit_from(state, closing, 0),
        Intent::Apply => tell(state, free, told, Notice::KillActive, apply::Stage::Checking { closing }),
        // 知らせる番号が今のページから外れたシートのヘルプは測っていない。
        Intent::Help if target != current => Err(refused(Comctl32Case::SheetMessage)),
        Intent::Help => tell(state, free, closing, Notice::Help, Stage::Helped { header: closing.header }),
        Intent::Remove(index) => {
            // 切り替える先と消したページは、PSN_KILLACTIVE の後で決める。
            let switch = Switch { closing, index, answer: Asked::Removal { handle: 0, template: 0 } };
            tell(state, free, closing, Notice::KillActive, switching::Stage::Deselecting { switch })
        }
        Intent::Switch(index) if target == 0 => {
            let turn = Turn { hwnd: closing.hwnd, index, after: After::Switching { closing, answer: Asked::Selection } };
            Ok(switching::turned(vec![(closing.header, "切り替えの PSHNOTIFY")], turn))
        }
        Intent::Switch(index) => tell(state, free, told, Notice::KillActive, switching::Stage::Deselecting { switch: Switch { closing, index, answer: Asked::Selection } }),
        Intent::Back => tell(state, free, closing, Notice::WizardBack, stepping::Stage::Stepped { closing, way: Way::Back }),
        Intent::Next => tell(state, free, closing, Notice::WizardNext, stepping::Stage::Stepped { closing, way: Way::Forward }),
        // 完了の知らせの前に、今のページへ WM_ENABLE の FALSE を送る。WM_CANCELMODE は来ない (guest/sheetwizard.golden)。
        Intent::Finish => call(Export::Send, vec![closing.page, WM_ENABLE, 0, 0], stepping::Stage::Disabled { closing }),
    }
}
