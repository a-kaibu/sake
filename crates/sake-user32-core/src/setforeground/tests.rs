use proptest::prelude::*;

use super::*;
use crate::testing::{thread_of, windows_of};

const HWND: Hwnd = Hwnd(0x10);

struct Plain(bool);

impl PlainWindows for Plain {
    fn plainly_captioned(&self, _: Hwnd) -> bool {
        self.0
    }
}

fn activity() -> impl Strategy<Value = Activity> {
    let focus = prop::sample::select(vec![HostFocus::Held, HostFocus::Lost]);
    let rank = prop::sample::select(vec![Rank::Front, Rank::Behind]);
    let active = prop::sample::select(vec![None, Some(HWND), Some(Hwnd(0x20))]);
    (focus, rank, active).prop_map(|(focus, rank, active)| Activity { focus, rank, active })
}

proptest! {
    #[test]
    fn every_combination_of_the_state_has_one_form(activity in activity(), hidden: bool) {
        let visibility = if hidden { Visibility::Hidden } else { Visibility::Visible };
        let mine = activity.active == Some(HWND);
        let front = mine && activity.rank == Rank::Front;
        let expected = if hidden && !front {
            Err(User32Case::HiddenWindow)
        } else if activity.focus == HostFocus::Lost {
            Err(User32Case::ForegroundElsewhere)
        } else if activity.active.is_none() {
            Ok(Bring::Claim)
        } else if !mine {
            Ok(Bring::Activate)
        } else if activity.rank == Rank::Behind {
            Ok(Bring::Foreground)
        } else {
            Ok(Bring::Already)
        };
        prop_assert_eq!(bring_case(visibility, activity, HWND), expected);
    }

    #[test]
    fn the_desktop_deactivates_only_a_front_window(activity in activity()) {
        let windows = windows_of(&[(HWND, 1)]);
        let plain = Plain(true);
        let view = Fronting { windows: &windows, plain: &plain, thread: thread_of(1), activity };
        let step = SetForegroundWindow::start(view, (Hwnd(DESKTOP),)).unwrap();
        let front = activity.focus == HostFocus::Held && activity.rank == Rank::Front;
        let expected = activity.active.filter(|_| front).map_or(Step::Done(Answer::new(TRUE)), |active| Step::Ask(Raise::Desktop { active }, ()));
        prop_assert_eq!(step, expected);
    }

    #[test]
    fn a_window_of_another_thread_is_raised_by_its_owner(activity in activity(), plain: bool) {
        let windows = windows_of(&[(HWND, 2)]);
        let plain = Plain(plain);
        let view = Fronting { windows: &windows, plain: &plain, thread: thread_of(1), activity };
        let step = SetForegroundWindow::start(view, (HWND,)).unwrap();
        prop_assert_eq!(step, Step::Ask(Raise::Across { owner: thread_of(2), hwnd: HWND }, ()));
    }
}
