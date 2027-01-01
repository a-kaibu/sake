//! 時間切れの欄の判断と、待っている時間切れの終わり方。

use proptest::prelude::*;

use crate::uring::{Completion, Entry, Instants, Operation, Schedule, Timebase, TimeoutRequest, Timer, Timers, Timespec, Update, Verdict, judge, nanoseconds};

fn done(user_data: u64, result: i32) -> Completion {
    Completion { user_data, result, flags: 0, chain: None, hidden: false }
}

fn timer(user_data: u64, deadline: u64, remaining: Option<u32>, (expiry_succeeds, quiet): (bool, bool)) -> Timer {
    Timer { user_data, clock: Timebase::Monotonic, absolute: false, deadline, remaining, expiry_succeeds, quiet, chain: None }
}

proptest! {
    #[test]
    fn a_time_is_read_from_seconds_and_nanoseconds(seconds in any::<i64>(), nanos in any::<i64>()) {
        let exact = i128::from(seconds).checked_mul(1_000_000_000).and_then(|whole| whole.checked_add(i128::from(nanos))).unwrap();
        let expected = (seconds >= 0 && nanos >= 0).then(|| u64::try_from(exact.min(i128::from(i64::MAX))).unwrap());
        prop_assert_eq!(nanoseconds(Timespec { seconds, nanos }), expected);
    }

    #[test]
    fn timeout_requests_read_their_fields(
        flags in prop_oneof![0_u32..0x80, any::<u32>()],
        offset in any::<u64>(),
        length in 0_u32..3,
        buffer_index in prop_oneof![Just(0_u16), Just(1)],
        file_index in prop_oneof![Just(0_u32), Just(1)],
    ) {
        let entry = Entry { opcode: 11, flags: 0, priority: 0, descriptor: -1, offset, address: 64, length, operation_flags: flags, user_data: 9, buffer_index, personality: 0, file_index };
        let refused = Verdict::Refused(done(9, -22));
        let perform = |operation| Verdict::Perform { operation, user_data: 9, quiet: false, fixed: false };
        let expected = if buffer_index != 0 || file_index != 0 || length != 1 || flags & !0x6D != 0 || flags & 0x0C == 0x0C {
            refused
        } else if flags & 0x40 != 0 {
            Verdict::Unheld(11)
        } else {
            perform(Operation::Timeout(TimeoutRequest {
                address: 64,
                count: u32::try_from(offset % (1 << 32)).unwrap(),
                clock: if flags & 0x08 != 0 { Timebase::Real } else { Timebase::Monotonic },
                absolute: flags & 1 != 0,
                expiry_succeeds: flags & 0x20 != 0,
            }))
        };
        prop_assert_eq!(judge(&entry), expected);
        let remove = Entry { opcode: 12, length: 0, ..entry };
        let expected = if buffer_index != 0 || file_index != 0 {
            refused
        } else if flags & 0x12 != 0 {
            if flags & !0x13 != 0 { refused } else { perform(Operation::TimeoutRemove { target: 64, update: Some(Update { address: offset, absolute: flags & 1 != 0, linked: flags & 0x10 != 0 }) }) }
        } else if flags != 0 {
            refused
        } else {
            perform(Operation::TimeoutRemove { target: 64, update: None })
        };
        prop_assert_eq!(judge(&remove), expected);
    }

    #[test]
    fn timers_end_by_time_count_or_removal(first in 1_u64..1000, gap in 1_u64..1000, count in 1_u32..5, succeeds in any::<bool>(), quiet in any::<bool>()) {
        let later = first.saturating_add(gap);
        let now = |monotonic| Instants { monotonic, real: 0 };
        let mut timers = Timers::default();
        timers.arm(timer(1, later, None, (succeeds, quiet)));
        timers.arm(timer(2, first, Some(count), (succeeds, quiet)));
        prop_assert_eq!(timers.soonest(now(0)), Some(first));
        prop_assert_eq!(timers.expire(now(first.saturating_sub(1))), Vec::new());
        // 数が満ちれば成功で終わる。
        let mut counted = timers.clone();
        prop_assert_eq!(counted.counted(count.saturating_sub(1)), Vec::new());
        prop_assert_eq!(counted.counted(1), if quiet { Vec::new() } else { vec![done(2, 0)] });
        prop_assert_eq!((counted.ended(), counted.soonest(now(0))), (1, Some(later)));
        // 時刻が来れば、早い順に ETIME。
        let mut expired = timers.clone();
        let answers = if quiet && succeeds { Vec::new() } else { vec![done(2, -62), done(1, -62)] };
        prop_assert_eq!(expired.expire(now(later)), answers);
        prop_assert_eq!((expired.ended(), expired.is_empty(), expired.soonest(now(0))), (2, true, None));
        // 取り消しは数えない。
        let mut removed = timers.clone();
        prop_assert_eq!(removed.cancel(Some(2)), Some(done(2, -125)));
        prop_assert_eq!(removed.cancel(Some(2)), None);
        prop_assert_eq!(removed.clone().cancel(None), Some(done(1, -125)));
        prop_assert_eq!((removed.ended(), removed.soonest(now(0))), (0, Some(later)));
        // 付け直せば、数では終わらない。
        let mut moved = timers;
        prop_assert!(moved.rearm(2, Schedule::At(later), now(0)));
        prop_assert!(!moved.rearm(3, Schedule::After(later), now(0)));
        prop_assert_eq!(moved.counted(count), Vec::new());
        prop_assert_eq!(moved.soonest(now(first)), Some(gap));
    }
}
