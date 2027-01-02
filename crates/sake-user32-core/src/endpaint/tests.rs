//! EndPaint の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::portable::PaintStructAt;
use sake_winapi::step::{Operation, Step};
use sake_winapi::guest::Va;

use super::{EndPaint, Ended, Ending, Finish, Held, PaintDcs, ended};
use crate::testing::{guest_of, memory_at, thread_of, windows_of};

const WINDOW: Hwnd = Hwnd(0x1_0010);
const AT: u32 = 0x0001_0000;

struct Dcs(Option<Held>, bool);

impl PaintDcs for Dcs {
    fn held(&self, _: u32, _: Hwnd) -> Option<Held> {
        self.0
    }

    fn released(&self, _: u32, _: Hwnd) -> bool {
        self.1
    }
}

fn held() -> impl Strategy<Value = Option<Held>> {
    prop_oneof![Just(None), Just(Some(Held::Other)), Just(Some(Held::Temporary)), Just(Some(Held::Kept))]
}

proptest! {
    #[test]
    fn the_end_follows_the_held_dc(dc in prop_oneof![Just(0u32), any::<u32>()], held in held(), released in any::<bool>()) {
        let got = ended(dc, held, released);
        prop_assert_eq!(got == Ended::Release, held == Some(Held::Temporary));
        prop_assert_eq!(got == Ended::Keep, held == Some(Held::Kept));
        prop_assert_eq!(got == Ended::Missing, held.is_none() && dc == 0);
    }

    #[test]
    fn the_asked_work_follows_the_dc(dc in any::<u32>(), held in held(), released in any::<bool>()) {
        let windows = windows_of(&[(WINDOW, 1)]);
        let dcs = Dcs(held, released);
        let mut memory = memory_at(AT, &[dc]);
        let view = Ending { windows: &windows, dcs: &dcs, thread: thread_of(1), guest: guest_of(&mut memory) };
        let step = EndPaint::start(view, (WINDOW, PaintStructAt::narrow(Va::new(AT))));
        match ended(dc, held, released) {
            Ended::Release => {
                let asked = matches!(step, Ok(Step::Ask(Finish::Release { dc: got, .. }, ())) if got == dc);
                prop_assert!(asked);
            }
            Ended::Keep => {
                let asked = matches!(step, Ok(Step::Ask(Finish::Keep { dc: got, .. }, ())) if got == dc);
                prop_assert!(asked);
            }
            Ended::Missing | Ended::Again => {
                let answered = matches!(step, Ok(Step::Done(answer)) if answer.value == 1);
                prop_assert!(answered);
            }
            Ended::Refused(_) => prop_assert!(step.is_err()),
        }
    }
}
