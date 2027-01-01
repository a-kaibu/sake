//! WINNLSEnableIME の性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Bool32, Hwnd};
use sake_winapi::step::{Operation, Step};

use super::{EnableIme, Enabling, Named, Switch, switch};
use crate::switches::Switches;
use crate::testing::{no_strays, thread_of, visible_window};

const WINDOW: Hwnd = Hwnd(0x1_0010);

proptest! {
    #[test]
    fn only_a_change_announces(japanese in any::<bool>(), enable in 0u32..2, on in any::<bool>(), focused in any::<bool>(), null in any::<bool>()) {
        let windows = visible_window(WINDOW, sake_geom::Point { x: 10, y: 10 });
        let mut ime = Switches::default();
        ime.set(thread_of(1), on);
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let view = Enabling { page, ime: &mut ime, windows: &windows, strays: no_strays(), thread: thread_of(1), focus: focused.then_some(WINDOW), started: false, announced: false };
        let hwnd = if null { Hwnd(0) } else { WINDOW };
        let step = EnableIme::start(view, (hwnd, Bool32(enable)));
        let changes = japanese && (enable != 0) != on;
        let announces = changes && switch(if null { Named::Null } else { Named::Own(WINDOW) }, focused.then_some(WINDOW), true) == Ok(Switch::Announce(WINDOW));
        let asked = matches!(step, Ok(Step::Ask(ask, _)) if ask.target == WINDOW && ask.first);
        prop_assert_eq!(asked, announces);
        let after = ime.is_on(thread_of(1));
        prop_assert_eq!(after, if changes { enable != 0 } else { on });
    }
}
