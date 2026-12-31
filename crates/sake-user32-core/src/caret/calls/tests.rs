//! 挿入点の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Extent, Hbitmap, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{CreateCaret, GetCaretPos, SetCaretShown, View};
use crate::caret::Carets;
use crate::testing::{guest_of, memory_at, no_strays, thread_of, windows_of};
use crate::windows::Windows;

const WINDOW: Hwnd = Hwnd(0x1_0000);
const OTHER: Hwnd = Hwnd(0x2_0000);

fn view<'a>(carets: &'a mut Carets, windows: &'a Windows, memory: &'a mut sake_ordered::BTreeMap<u32, u8>) -> View<'a> {
    View { carets, thread: thread_of(1), controlled: false, windows, strays: no_strays(), guest: guest_of(memory) }
}

proptest! {
    #[test]
    fn a_caret_takes_the_asked_size(cx in any::<i32>(), cy in any::<i32>()) {
        let windows = windows_of(&[(WINDOW, 1)]);
        let (mut carets, mut memory) = (Carets::default(), memory_at(0x3_0000, &[]));
        let args = (WINDOW, Hbitmap(0), Extent(cx), Extent(cy));
        let Ok(Step::Done(answer)) = CreateCaret::start(view(&mut carets, &windows, &mut memory), args) else { panic!("答える") };
        prop_assert_eq!(answer.value, TRUE);
        prop_assert_eq!(carets.of(thread_of(1)).owner(), Some(WINDOW));
    }

    #[test]
    fn a_caret_position_is_written(x in 0_i64..100_000, y in 0_i64..100_000) {
        let windows = windows_of(&[(WINDOW, 1)]);
        let (mut carets, mut memory) = (Carets::default(), memory_at(0x3_0000, &[]));
        let Ok(Step::Ask(_, out)) = GetCaretPos::start(view(&mut carets, &windows, &mut memory), (Va::new(0x3_0000),)) else { panic!("尋ねる") };
        let Ok(Step::Done(answer)) = GetCaretPos::resume(view(&mut carets, &windows, &mut memory), out, Some((x, y))) else { panic!("答える") };
        prop_assert_eq!(answer.value, TRUE);
        let written = guest_of(&mut memory).words::<2>(Va::new(0x3_0000)).expect("読める");
        prop_assert_eq!(written.map(i64::from), [x, y]);
    }

    #[test]
    fn hiding_answers_by_the_owner(other in any::<bool>()) {
        let windows = windows_of(&[(WINDOW, 1), (OTHER, 1)]);
        let (mut carets, mut memory) = (Carets::default(), memory_at(0x3_0000, &[]));
        let args = (WINDOW, Hbitmap(0), Extent(1), Extent(1));
        let Ok(Step::Done(_)) = CreateCaret::start(view(&mut carets, &windows, &mut memory), args) else { panic!("作る") };
        let asked = if other { OTHER } else { WINDOW };
        let Ok(Step::Ask(_, next)) = SetCaretShown::<false>::start(view(&mut carets, &windows, &mut memory), (asked,)) else { panic!("尋ねる") };
        let Ok(Step::Done(answer)) = SetCaretShown::<false>::resume(view(&mut carets, &windows, &mut memory), next, false) else { panic!("答える") };
        prop_assert_eq!(answer.value, if other { FALSE } else { TRUE });
    }
}
