use proptest::prelude::*;

use crate::pidns::Shown;
use crate::userns::Global;
use super::super::*;

/// 既定の動作で捨てるシグナルの番号 (signal(7) の Ign)。
const DISCARDED: [u8; 4] = [17, 18, 23, 28];

proptest! {
    #[test]
    fn the_first_process_of_a_namespace_is_shielded(number in 1_u32..=64, sender in 0_u32..3, handled: bool, faulted: bool) {
        let signal = Signal::numbered(number).ok_or(TestCaseError::reject("番号"))?;
        let forced = number == 9 || number == 19;
        let mut handlers = ProcessSignals::default();
        handlers.protect();
        if handled && !forced {
            let action = Action { handler: 0x1000, ..Action::default() };
            prop_assert!(handlers.action(number, Some(action)).is_ok());
        }
        if faulted {
            handlers.surrender(signal);
        }
        let unhandled = !faulted && (!handled || forced);
        prop_assert_eq!(handlers.shields(signal), unhandled && !forced);
        let cause = Cause::Sent { process: Shown::initial(sender), user: Global::new(0) };
        prop_assert_eq!(handlers.refuses(signal, cause), unhandled && (!forced || sender != 0));
        prop_assert_eq!(handlers.refuses(signal, Cause::Kernel), unhandled && !forced);

        let mut signals = Signals::default();
        let sent = signals.send(&mut handlers, signal, cause, Queue::Process);
        if unhandled && (!forced || sender != 0) {
            prop_assert_eq!((sent, signals.any_pending(&handlers)), (Sent::Passed, false));
        } else if handlers.defaults(signal) && !DISCARDED.contains(&signal.number()) {
            prop_assert!(sent == Sent::Ends || signals.any_pending(&handlers));
        }
        prop_assert!(!handlers.forked().shields(signal));
    }
}
