use proptest::prelude::*;

use super::*;

const WINDOW: Hwnd = Hwnd(0x1_0010);
const OWNER: Hwnd = Hwnd(0x1_0020);

fn args(message: u32, lparam: u32) -> (Hwnd, MessageNumber, MessageWparam, MessageLparam) {
    (WINDOW, MessageNumber(message), MessageWparam(0), MessageLparam(u64::from(lparam)))
}

proptest! {
    #[test]
    fn a_created_window_asks_its_owner_and_answers_the_widths_in_turn(widths: Vec<u32>) {
        let mut tips = BTreeMap::new();
        let Step::Ask(Request::Owner(WINDOW), next) = TipProc::start(Tips { tips: &mut tips }, args(WM_CREATE, 0)).unwrap() else { panic!() };
        let Step::Ask(Request::Send(format), next) = TipProc::resume(Tips { tips: &mut tips }, next, Told::Owner(Some(OWNER))).unwrap() else { panic!() };
        prop_assert_eq!(format, Message { hwnd: OWNER, message: WM_NOTIFYFORMAT, wparam: WINDOW.0, lparam: NF_QUERY });
        let Step::Ask(Request::Send(query), next) = TipProc::resume(Tips { tips: &mut tips }, next, Told::Value(2)).unwrap() else { panic!() };
        prop_assert_eq!(query.message, WM_QUERYUISTATE);
        let queried = TipProc::resume(Tips { tips: &mut tips }, next, Told::Value(3)).unwrap();
        prop_assert!(matches!(queried, Step::Done(answer) if answer == Answer::new(0)));
        let mut last = u32::MAX;
        for width in widths {
            let set = TipProc::start(Tips { tips: &mut tips }, args(TTM_SETMAXTIPWIDTH, width)).unwrap();
            prop_assert!(matches!(set, Step::Done(answer) if answer == Answer::new(last)));
            last = width;
        }
        TipProc::start(Tips { tips: &mut tips }, args(WM_NCDESTROY, 0)).unwrap();
        prop_assert!(tips.is_empty());
    }

    #[test]
    fn a_message_without_state_or_record_is_refused(message: u32) {
        let mut tips = BTreeMap::new();
        let handled = [WM_CREATE, WM_DESTROY, WM_GETMINMAXINFO, WM_NCCREATE, WM_NCDESTROY, WM_NCCALCSIZE, WM_STYLECHANGING, WM_STYLECHANGED, WM_UAHDESTROYWINDOW, WM_THEMECHANGED];
        let started = TipProc::start(Tips { tips: &mut tips }, args(message, 0));
        prop_assert_eq!(started.is_err(), !handled.contains(&message));
    }
}
