use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::error::WinError;

use super::*;
use crate::dialog::fake::{DIALOG, Fake, child};

#[test]
fn the_first_paint_goes_from_the_frame_to_the_children() {
    let acts = painted(DIALOG, &[child(0)], None);
    assert_eq!(acts, [send(DIALOG, WM_NCPAINT, 1, 0), Act::Erase(DIALOG), send(DIALOG, WM_PAINT, 0, 0), send(child(0), WM_PAINT, 0, 0), Act::Present(DIALOG)]);
}

proptest! {
    #[test]
    fn showing_exposes_the_visible_children(count in 0u32..8, behind in any::<bool>()) {
        let fake = Fake::new(count);
        let acts = showing(&fake.windows, behind, DIALOG);
        let exposed = acts.iter().filter(|act| matches!(act, Act::Expose(_))).count();
        prop_assert_eq!(exposed, usize::try_from(count).map_err(|error| TestCaseError::fail(error.to_string()))?);
        prop_assert_eq!(acts.last(), Some(&Act::Present(DIALOG)));
        let flags = if behind { 0x1000_1857 } else { 0x5000_1857 };
        let moved = Act::Changed { hwnd: DIALOG, flags };
        prop_assert!(acts.contains(&moved));
    }

    #[test]
    fn a_hidden_modeless_box_keeps_the_activation_error(japanese in any::<bool>()) {
        let mut fake = Fake::new(1);
        fake.windows.get_mut(child(0)).ok_or_else(|| TestCaseError::fail("子が無い"))?.style |= 0x0001_0000;
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let acts = focused(&fake, DIALOG, false, Woken::FromOtherApp, page).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        let error = if japanese { WinError::FILE_NOT_FOUND } else { WinError::INVALID_HANDLE };
        prop_assert_eq!(acts.first(), Some(&Act::Focus(child(0))));
        prop_assert_eq!(acts.last(), Some(&Act::Error(error)));
    }
}

#[test]
fn an_inactive_thread_activates_first() {
    let fake = Fake::new(1);
    assert_eq!(start(&fake, crate::testing::thread_of(1), DIALOG), Ok(Start::Activate { owner: None, behind: Activating::ImeWindow }));
}

#[test]
fn a_box_without_a_tab_stop_cannot_be_focused() {
    let fake = Fake::new(0);
    assert_eq!(focused(&fake, DIALOG, true, Woken::FromOtherApp, CodePage::Western), Err(User32Case::DialogWithoutTabStop));
}

#[test]
fn only_a_push_button_target_skips_the_default_id_without_one() {
    let asked = Act::Send { hwnd: DIALOG, message: DM_GETDEFID, wparam: 0, lparam: 0 };
    let mut fake = Fake::new(1);
    for push in [false, true] {
        if push {
            fake.buttons.insert(child(0), false);
        }
        let acts = focused(&fake, DIALOG, false, Woken::FromOtherApp, CodePage::Western);
        assert_eq!(acts.map(|acts| acts.contains(&asked)), Ok(!push));
    }
}
