use proptest::prelude::*;

use super::*;
use crate::dialog::fake::{DIALOG, Fake, child};

#[test]
fn the_owner_is_stopped_before_it_loses_the_focus() {
    let owner = Hwnd(8);
    let stopped = [send(owner, WM_CANCELMODE, 0, 0), Act::Unfocus, Act::Disable(owner), send(owner, WM_ENABLE, FALSE, 0)];
    assert_eq!(disable(owner, true), stopped);
    assert_eq!(disable(owner, false).len(), 3);
}

#[test]
fn enabling_undoes_the_stop() {
    assert_eq!(enable(Some(Hwnd(8))), [Act::Undisable(Hwnd(8)), send(Hwnd(8), WM_ENABLE, TRUE, 0)]);
    assert_eq!(enable(None), []);
}

proptest! {
    #[test]
    fn a_press_on_a_button_moves_the_default(count in 2u32..6, pressed in 0u32..6, default in 0u32..6) {
        prop_assume!(pressed < count && default < count);
        let mut fake = Fake::new(count);
        fake.buttons = (0..count).map(|at| (child(at), at == default)).collect();
        let acts = press(&fake, DIALOG, child(pressed)).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        let became = Act::Default { hwnd: child(pressed), default: true };
        prop_assert!(acts.contains(&became));
        let asked = acts.contains(&send(DIALOG, DM_GETDEFID, 0, 0));
        prop_assert_eq!(asked, pressed == default);
        let dropped = Act::Default { hwnd: child(default), default: false };
        prop_assert_eq!(acts.contains(&dropped), pressed != default);
    }
}

#[test]
fn a_press_on_the_dialog_is_refused() {
    assert_eq!(press(&Fake::new(1), DIALOG, DIALOG), Err(User32Case::DialogBackgroundPress));
}
