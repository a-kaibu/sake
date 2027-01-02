//! 連結の時間切れの判断の性質。

use proptest::prelude::*;

use crate::uring::{Cancellation, Entry, Guard, Guarding, Instants, LINK_TIMEOUT, LinkRequest, Operation, Schedule, Timebase, Verdict, judge};

proptest! {
    #[test]
    fn link_timeouts_are_checked_as_linux_does(flags in 0_u32..256, length in 0_u32..3, offset in 0_u64..3, buffer_index in 0_u16..2, file_index in 0_u32..2, address in any::<u64>()) {
        let entry = Entry { opcode: LINK_TIMEOUT, flags: 0, priority: 0, descriptor: -1, offset, address, length, operation_flags: flags, user_data: 5, buffer_index, personality: 0, file_index, address3: 0 };
        // 手本: 6.8 の `__io_timeout_prep`。
        let (absolute, boot, real, repeating) = (flags & 1 != 0, flags & 4 != 0, flags & 8 != 0, flags & 64 != 0);
        let valid = buffer_index == 0 && file_index == 0 && length == 1 && offset == 0 && flags & !(1 | 4 | 8 | 32 | 64) == 0 && !(boot && real) && !(repeating && absolute);
        let expected = if valid {
            let clock = if real { Timebase::Real } else if boot { Timebase::Boot } else { Timebase::Monotonic };
            Verdict::Perform { operation: Operation::LinkTimeout(LinkRequest { address, clock, absolute }), user_data: 5, quiet: false, fixed: false }
        } else {
            Verdict::Refused(crate::uring::Completion { user_data: 5, result: -22, flags: 0, chain: None, hidden: false })
        };
        prop_assert_eq!(judge(&entry), expected);
    }

    #[test]
    fn a_guard_follows_only_a_bare_request(user_data in any::<u64>()) {
        let guard = Guard { user_data, schedule: Schedule::After(1), clock: Timebase::Monotonic, quiet: false };
        prop_assert!(Guarding::Bare.takes_guard());
        prop_assert!(!Guarding::Stray.takes_guard());
        prop_assert!(!Guarding::Guarded(guard).takes_guard());
    }

    #[test]
    fn a_watch_counts_down_and_answers_as_linux_does(length in 0_u64..1000, later in 0_u64..2000, monotonic in 0_u64..1000, real in 0_u64..1000, at in 0_u64..3000, absolute in any::<bool>(), wall in any::<bool>(), quiet in any::<bool>(), head in any::<u64>()) {
        let clock = if wall { Timebase::Real } else { Timebase::Monotonic };
        let schedule = if absolute { Schedule::At(at) } else { Schedule::After(length) };
        let now = Instants { monotonic, real };
        let guard = Guard { user_data: 7, schedule, clock, quiet };
        let mut watch = guard.armed(head, now);
        prop_assert_eq!((watch.user_data(), watch.head(), watch.clock()), (7, head, clock));
        // 手本: 長さは起きてからの時刻で、時刻は指した時計で比べる。
        let passed = Instants { monotonic: monotonic.checked_add(later).unwrap(), real: real.checked_add(later).unwrap() };
        let (current, end) = match (absolute, wall) {
            (false, _) => (passed.monotonic, monotonic.checked_add(length).unwrap()),
            (true, false) => (passed.monotonic, at),
            (true, true) => (passed.real, at),
        };
        prop_assert_eq!(watch.overdue(passed), current.checked_sub(end));
        prop_assert_eq!(watch.remaining(passed), end.saturating_sub(current));
        watch.rearm(Schedule::After(length), passed);
        prop_assert_eq!(watch.remaining(passed), length);
        prop_assert_eq!(watch.overdue(passed), (length == 0).then_some(0));
        for (completion, result) in [(guard.dismissed(), -125), (watch.dismissed(), -125), (watch.fired(Cancellation::Found), -62), (watch.fired(Cancellation::Missing), -2)] {
            prop_assert_eq!((completion.user_data, completion.result, completion.flags, completion.chain, completion.hidden), (7, result, 0, None, quiet));
        }
    }
}
