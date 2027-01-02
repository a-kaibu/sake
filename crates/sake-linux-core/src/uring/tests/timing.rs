//! 時間切れの欄の判断と、待っている時間切れの終わり方。

use proptest::prelude::*;

use crate::uring::{Completion, Entry, Instants, Operation, Repeat, Schedule, Timebase, TimeoutRequest, Timer, Timers, Timespec, Update, Verdict, judge, nanoseconds};

fn done(user_data: u64, result: i32) -> Completion {
    Completion { user_data, result, flags: 0, chain: None, hidden: false }
}

fn timer(user_data: u64, deadline: u64, remaining: Option<u32>, (expiry_succeeds, quiet): (bool, bool)) -> Timer {
    Timer { user_data, clock: Timebase::Monotonic, absolute: false, deadline, remaining, repeat: None, expiry_succeeds, quiet, chain: None, thread: 7 }
}

proptest! {
    #[test]
    fn timers_name_the_threads_they_wake(deadlines in proptest::collection::vec((0_u64..20, 1_u32..5), 0..6), now in 0_u64..20) {
        let mut timers = Timers::default();
        for &(deadline, thread) in &deadlines {
            timers.arm(Timer { thread, ..timer(1, deadline, None, (false, false)) });
        }
        timers.expire(Instants { monotonic: now, real: now }, 16);
        // 手本: 時刻の早い順 (同じなら出した順) に、時刻の来たものを出したスレッド。
        let mut due: Vec<(u64, u32)> = deadlines.iter().copied().filter(|&(deadline, _)| deadline <= now).collect();
        due.sort_by_key(|&(deadline, _)| deadline);
        let woken: Vec<u32> = due.into_iter().map(|(_, thread)| thread).collect();
        prop_assert_eq!(timers.take_woken(), woken);
        prop_assert_eq!(timers.take_woken(), Vec::<u32>::new());
    }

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
        let entry = Entry { opcode: 11, flags: 0, priority: 0, descriptor: -1, offset, address: 64, length, operation_flags: flags, user_data: 9, buffer_index, personality: 0, file_index, address3: 0 };
        let refused = Verdict::Refused(done(9, -22));
        let perform = |operation| Verdict::Perform { operation, user_data: 9, quiet: false, fixed: false };
        let expected = if buffer_index != 0 || file_index != 0 || length != 1 || flags & !0x6D != 0 || flags & 0x0C == 0x0C || (flags & 0x40 != 0 && flags & 1 != 0) {
            refused
        } else {
            perform(Operation::Timeout(TimeoutRequest {
                address: 64,
                count: u32::try_from(offset % (1 << 32)).unwrap(),
                clock: if flags & 0x08 != 0 { Timebase::Real } else if flags & 0x04 != 0 { Timebase::Boot } else { Timebase::Monotonic },
                absolute: flags & 1 != 0,
                expiry_succeeds: flags & 0x20 != 0,
                repeating: flags & 0x40 != 0,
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
        prop_assert_eq!(timers.expire(now(first.saturating_sub(1)), 8), Vec::new());
        // 数が満ちれば成功で終わる。
        let mut counted = timers.clone();
        prop_assert_eq!(counted.counted(count.saturating_sub(1)), Vec::new());
        prop_assert_eq!(counted.counted(1), if quiet { Vec::new() } else { vec![done(2, 0)] });
        prop_assert_eq!((counted.ended(), counted.soonest(now(0))), (1, Some(later)));
        // 時刻が来れば、早い順に ETIME。
        let mut expired = timers.clone();
        let answers = if quiet && succeeds { Vec::new() } else { vec![done(2, -62), done(1, -62)] };
        prop_assert_eq!(expired.expire(now(later), 8), answers);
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

    #[test]
    fn timers_overdue_less_than_the_floor_keep_waiting(deadline in 1_u64..1000, late in 0_u64..1000, floor in 0_u64..2000) {
        let mut timers = Timers::default();
        timers.arm(timer(1, deadline, None, (false, false)));
        let answers = timers.expire_overdue(Instants { monotonic: deadline.saturating_add(late), real: 0 }, 8, floor);
        prop_assert_eq!(answers, if late >= floor { vec![done(1, -62)] } else { Vec::new() });
        prop_assert_eq!(timers.is_empty(), late >= floor);
    }

    #[test]
    fn repeating_timers_end_by_count_or_room(period in 1_u64..1000, times in 1_u32..5, room in 0_u32..3) {
        let now = |monotonic| Instants { monotonic, real: 0 };
        let repeating = |left| Timer { repeat: Some(Repeat { schedule: Schedule::After(period), left }), ..timer(1, period, None, (false, true)) };
        let more = Completion { flags: 2, ..done(1, -62) };
        let mut timers = Timers::default();
        timers.arm(repeating(Some(times)));
        // 空きがあれば、回数の残る間は続きのある答え。最後の回は続きが無い。
        let mut at = period;
        for _ in 1..times {
            prop_assert_eq!(timers.expire(now(at), 1), vec![more]);
            prop_assert_eq!(timers.soonest(now(at)), Some(period));
            at = at.saturating_add(period);
        }
        prop_assert_eq!(timers.expire(now(at), 1), vec![done(1, -62)]);
        prop_assert_eq!((timers.is_empty(), timers.ended()), (true, times));
        // 空きが無ければ、そこで終わる。
        let mut endless = Timers::default();
        endless.arm(repeating(None));
        // 遅れて調べれば、過ぎた回の分だけ置く。
        let mut late = endless.clone();
        let answers = late.expire(now(period.saturating_mul(3)), 8);
        prop_assert_eq!(answers, vec![more; 3]);
        let answers = endless.expire(now(period), room);
        prop_assert_eq!(&answers, &vec![if room == 0 { done(1, -62) } else { more }]);
        prop_assert_eq!(endless.is_empty(), room == 0);
        // 付け直せば、次からもその長さ。
        if endless.rearm(1, Schedule::After(times.into()), now(period)) {
            let end = period.saturating_add(times.into());
            prop_assert_eq!(endless.expire(now(end), 1), vec![more]);
            prop_assert_eq!(endless.soonest(now(end)), Some(times.into()));
        }
    }
}
