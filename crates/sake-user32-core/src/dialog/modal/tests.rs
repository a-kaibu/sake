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

proptest! {
    #[test]
    fn keys_are_routed_by_the_kind_of_dialog(message in 0x0100u32..=0x0109, boxed in any::<bool>(), inside in any::<bool>()) {
        let sent = crate::dialog::fake::msg(DIALOG, message);
        prop_assert_eq!(route(&sent, Where { boxed, inside }), Ok(if boxed { Route::Box } else { Route::Keys }));
        let press = crate::dialog::fake::msg(DIALOG, WM_LBUTTONDOWN);
        prop_assert_eq!(route(&press, Where { boxed, inside }), Ok(if inside { Route::Press } else { Route::Dispatch }));
    }

    #[test]
    fn keys_are_asked_with_a_copy_of_the_message(at in 0u32..3, vk in 0u64..256) {
        let fake = Fake::new(3);
        let mut down = crate::dialog::fake::msg(child(at), 0x0100);
        down.wparam = vk;
        let acts = keys(&fake, DIALOG, down).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let asked = matches!(acts.as_deref(), Some([Act::AskKey { hwnd, dialog: DIALOG, wparam }, Act::Follow(_)]) if *hwnd == child(at) && u64::from(*wparam) == vk);
        prop_assert!(asked);
        let released = crate::dialog::fake::msg(child(at), 0x0101);
        prop_assert!(matches!(keys(&fake, DIALOG, released), Ok(None)));
    }

    #[test]
    fn the_owner_hears_of_idleness_once(owned in any::<bool>(), told in any::<bool>()) {
        let mut fake = Fake::new(0);
        fake.modal.owner = owned.then_some(Hwnd(8));
        fake.modal.idle_told = told;
        let sent = idle(&fake.modal, DIALOG);
        prop_assert_eq!(sent, (owned && !told).then(|| send(Hwnd(8), WM_ENTERIDLE, 0, DIALOG.0)));
    }
}
