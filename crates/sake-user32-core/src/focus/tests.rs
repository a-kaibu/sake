//! フォーカスの移りの、任意の呼び出しの列についての性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Answer;

use super::{Focus, Gain, Gained, Notice, Refused, again, discard, gain, get_focus, lose, release};
use crate::marks::WindowMarks;

/// 任意の移り先と様子。
fn gains() -> impl Strategy<Value = Gain> {
    (1..4_u32, any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>(), 0..3_u32)
        .prop_map(|(to, behind, to_detached, from_detached, from_ended_sheet, shown, partner)| Gain { to: Hwnd(to), behind, to_detached, from_detached, from_ended_sheet, shown, partner })
}

/// `at` を `notices` の何番目に持つか。
fn place(notices: &[Notice], at: Notice) -> Option<usize> {
    notices.iter().position(|notice| *notice == at)
}

proptest! {
    /// 得るとフォーカスはそのウィンドウで、失う側の知らせは得る側の知らせより前。拒むと何も変わらない。
    #[test]
    fn a_gain_moves_the_focus_and_says_so_in_order(from in gains(), to in gains()) {
        let (mut slot, mut marks) = (Focus::default(), WindowMarks::default());
        let first = gain(&mut slot, &mut marks, Gain { from_detached: false, ..from });
        prop_assert!(matches!(first, Ok(Gained::First(_))));
        prop_assert_eq!(slot.hwnd(), Some(from.to));
        prop_assert_eq!(marks.ime_status_open(from.to), from.shown);
        let second = gain(&mut slot, &mut marks, to);
        if to.to == from.to {
            prop_assert_eq!(second, Ok(Gained::Kept));
            prop_assert_eq!(slot.hwnd(), Some(from.to));
        } else if to.to_detached || to.from_detached {
            prop_assert_eq!(second, Err(Refused::Detached));
            prop_assert_eq!(slot.hwnd(), Some(from.to));
        } else {
            prop_assert_eq!(slot.hwnd(), Some(to.to));
            let Ok(Gained::Moved(notices)) = second else { return Err(TestCaseError::fail("移らない")) };
            let kill = place(&notices, Notice::Kill { from: from.to, next: to.to.0 });
            let succeed = place(&notices, Notice::Succeed);
            prop_assert_eq!(kill < succeed, to.behind || to.from_ended_sheet);
            prop_assert_eq!(notices.contains(&Notice::InvalidParameter), to.from_ended_sheet);
            let lost = place(&notices, Notice::Context { at: from.to, gained: false });
            let got = place(&notices, Notice::Context { at: to.to, gained: true });
            prop_assert!(kill < lost && lost < got);
            prop_assert_eq!(notices.last(), Some(&Notice::Set { at: to.to, previous: from.to.0 }));
            prop_assert_eq!(place(&notices, Notice::KeepStatus(to.to)).is_some(), from.shown);
            prop_assert!(!marks.ime_status_open(from.to) && !marks.ime_status_open(to.to));
        }
        let [kill, lost, got, set] = again(to.to);
        prop_assert_eq!(kill, Notice::Kill { from: to.to, next: to.to.0 });
        prop_assert_eq!([lost, got], [Notice::Context { at: to.to, gained: false }, Notice::Context { at: to.to, gained: true }]);
        prop_assert_eq!(set, Notice::Set { at: to.to, previous: to.to.0 });
    }

    /// 外す三つの口は、持っていたウィンドウにだけ知らせ、外した後は何も持たない。拒むと何も変わらない。
    #[test]
    fn losing_the_focus_tells_only_its_holder(held in gains(), next in 0..5_u32, behind in any::<bool>(), detached in any::<bool>()) {
        let mut marks = WindowMarks::default();
        let holding = |marks: &mut WindowMarks| {
            let mut slot = Focus::default();
            let gained = gain(&mut slot, marks, Gain { from_detached: false, ..held });
            (slot, gained.is_ok())
        };
        let (mut slot, _) = holding(&mut marks);
        prop_assert_eq!(lose(&mut slot, next), vec![Notice::Kill { from: held.to, next }, Notice::Context { at: held.to, gained: false }]);
        prop_assert_eq!((slot.hwnd(), lose(&mut slot, next)), (None, Vec::new()));
        let (mut slot, _) = holding(&mut marks);
        prop_assert_eq!(discard(&mut slot), vec![Notice::Context { at: held.to, gained: false }]);
        prop_assert_eq!((slot.hwnd(), discard(&mut slot)), (None, Vec::new()));
        let (mut slot, _) = holding(&mut marks);
        let released = release(&mut slot, behind, |_| detached);
        if behind || detached {
            prop_assert_eq!(released, Err(if behind { Refused::Behind } else { Refused::Detached }));
            prop_assert_eq!(slot.hwnd(), Some(held.to));
        } else {
            let told = vec![Notice::Succeed, Notice::Kill { from: held.to, next: 0 }, Notice::Context { at: held.to, gained: false }];
            prop_assert_eq!(released, Ok(Some((held.to, told))));
            prop_assert_eq!(release(&mut slot, behind, |_| detached), Ok(None));
        }
    }

    /// どの順に得て外しても、持つのは最後に得たウィンドウだけ。
    #[test]
    fn the_focus_follows_a_single_slot(steps in prop::collection::vec(prop::option::of(gains()), 0..30)) {
        let (mut slot, mut marks, mut model) = (Focus::default(), WindowMarks::default(), None);
        for step in steps {
            if let Some(wanted) = step {
                if gain(&mut slot, &mut marks, wanted).is_ok() {
                    model = Some(wanted.to);
                }
            } else {
                prop_assert_eq!(slot.take(), model.take());
            }
            prop_assert_eq!(slot.hwnd(), model);
            prop_assert_eq!(get_focus(slot, ()), Ok(Answer::new(model.map_or(0, |hwnd| hwnd.0))));
        }
    }
}
