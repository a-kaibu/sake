use proptest::prelude::*;
use sake_winapi::args::ExitNumber;

use super::*;

proptest! {
    #[test]
    fn a_departure_carries_what_was_asked(raw: u32) {
        prop_assert_eq!(Leaves::<ExitThread>::start((), (ExitNumber(raw),))?, Step::Ask(Departure::Thread(raw), ()));
        prop_assert_eq!(Leaves::<ExitProcess>::start((), (ExitNumber(raw),))?, Step::Ask(Departure::Process(raw), ()));
        prop_assert_eq!(Leaves::<SwitchToFiber>::start((), (Va::new(raw),))?, Step::Ask(Departure::Fiber(Va::new(raw)), ()));
    }
}
