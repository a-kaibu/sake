//! ShowOwnedPopups の性質。

use proptest::prelude::*;
use sake_winapi::args::{Bool32, Hwnd};
use sake_winapi::step::{Operation, Step};

use super::{Popups, ShowOwnedPopups};
use crate::marks::WindowMarks;
use crate::testing::{Styled, no_strays, thread_of, windows_styled};
use crate::window::Family;

const ROOT: Hwnd = Hwnd(0x1_0010);
const OWNED: Hwnd = Hwnd(0x1_0020);

proptest! {
    #[test]
    fn only_the_owned_are_told(show in 0u32..2, visible in any::<bool>(), hidden_by_owner in any::<bool>(), linked in any::<bool>()) {
        let root = Styled { thread: 1, family: Family::Top, children: Vec::new(), style: 0, ex_style: 0, visible: true };
        let family = if linked { Family::Owned { owner: ROOT } } else { Family::Top };
        let popup = Styled { thread: 1, family, children: Vec::new(), style: 0, ex_style: 0, visible };
        let windows = windows_styled([(ROOT, root), (OWNED, popup)]);
        let mut marks = WindowMarks::default();
        marks.set_hidden_by_owner(OWNED, hidden_by_owner);
        let order = [OWNED, ROOT];
        let view = Popups { windows: &windows, strays: no_strays(), order: &order, marks: &marks, thread: thread_of(1) };
        let due = linked && if show != 0 { hidden_by_owner } else { visible };
        let step = ShowOwnedPopups::start(view, (ROOT, Bool32(show)));
        let told = matches!(step, Ok(Step::Ask(ref ask, ())) if ask.targets == [OWNED] && ask.opening == (show != 0));
        prop_assert_eq!(told, due);
        let quiet = matches!(step, Ok(Step::Done(answer)) if answer.value == 1);
        prop_assert_eq!(quiet, !due);
    }
}
