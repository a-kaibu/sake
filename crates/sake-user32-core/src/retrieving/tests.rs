use proptest::prelude::*;
use sake_winapi::portable::Portable;
use sake_winapi::word::Word;

use super::*;
use crate::testing::windows_of;

const HWND: Hwnd = Hwnd(0x10);

proptest! {
    #[test]
    fn the_window_argument_picks_the_target(
        hwnd in prop::sample::select(vec![0, THREAD_ONLY, HWND.0, 0x99]),
        flags in 0u32..16,
        first: u32,
        last: u32,
    ) {
        let windows = windows_of(&[(HWND, 1)]);
        let view = || Looking { windows: &windows };
        let out = MsgAt::from_slot(0x1000, Word::Narrow).unwrap();
        let range = MessageRange { first, last };
        let peeked = PeekMessage::start(view(), (out, Hwnd(hwnd), MessageNumber(first), MessageNumber(last), Flags(flags)));
        prop_assert_eq!(peeked.is_err(), flags > 3);
        let got = GetMessage::start(view(), (out, Hwnd(hwnd), MessageNumber(first), MessageNumber(last))).unwrap();
        let target = match hwnd {
            0 => Some(Target::Any),
            THREAD_ONLY => Some(Target::Thread),
            value if value == HWND.0 => Some(Target::Window(HWND)),
            _ => None,
        };
        let expected = |wait, answer| {
            target.map_or(Step::Ask(Lookup::Missing { hwnd, answer }, ()), |target| {
                Step::Ask(Lookup::Take { out, filter: Filter::new(target, range), wait }, ())
            })
        };
        prop_assert_eq!(got, expected(Wait::Block, Failed::Error));
        if let Ok(step) = peeked {
            let taken = if flags & 1 == 1 { Taken::Removed } else { Taken::Left };
            prop_assert_eq!(step, expected(Wait::Poll(taken), Failed::Nothing));
        }
    }
}
