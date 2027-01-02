use super::BadTimeout;
use proptest::prelude::*;

use super::{INVALID, Idle, Next, SET_SIZE, State, members, milliseconds, next, returned, set, timeval, words};

proptest! {
    #[test]
    fn events_follow_the_state(events: u16, readable: bool, writable: bool, read_ended: bool, write_ended: bool) {
        let got = returned(events, State { readable, writable, read_ended, write_ended });
        let hung = read_ended && events & 0x00D1 != 0 || write_ended && events & 0x0104 != 0;
        prop_assert_eq!(got & INVALID, 0);
        prop_assert_eq!(got & 0x10 != 0, hung);
        prop_assert_eq!(got & 0x04 != 0, writable && !hung && events & 0x04 != 0);
        prop_assert_eq!(got & 0x01 != 0, readable && events & 0x01 != 0);
    }

    #[test]
    fn sets_hold_their_descriptors(numbers in prop::collection::btree_set(0..SET_SIZE, 0..20), count in 0..=SET_SIZE) {
        let length = usize::try_from(words(SET_SIZE).unwrap()).unwrap();
        let all: Vec<u32> = numbers.iter().copied().collect();
        let below: Vec<u32> = all.iter().copied().filter(|number| *number < count).collect();
        prop_assert_eq!(members(&set(&all, length), count), below);
        prop_assert_eq!(words(count), Some(count.div_ceil(32)));
        prop_assert_eq!(words(SET_SIZE + 1), None);
    }

    #[test]
    fn times_become_nanoseconds(millis in 0..i32::MAX, seconds in 0..1000_u64, micros in 0..1_000_000_u32) {
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&seconds.to_le_bytes());
        bytes[8..12].copy_from_slice(&micros.to_le_bytes());
        prop_assert_eq!(timeval(bytes), Some(seconds.wrapping_mul(1_000_000_000).wrapping_add(u64::from(micros).wrapping_mul(1000))));
        prop_assert_eq!(milliseconds(millis), Ok(Some(u64::try_from(millis).unwrap().wrapping_mul(1_000_000))));
        prop_assert_eq!(milliseconds(-1), Ok(None));
        prop_assert_eq!(milliseconds(-2), Err(BadTimeout));
        bytes[8..12].copy_from_slice(&1_000_000_u32.to_le_bytes());
        prop_assert_eq!(timeval(bytes), None);
    }

    #[test]
    fn idle_calls_wait_until_their_deadline(now: u32, limit: Option<u32>, later: u32, input: bool, outside: bool) {
        let (now, later) = (u64::from(now), u64::from(later));
        let limit = limit.map(u64::from);
        let first = next(Idle { now, until: None, limit, input, outside });
        match first {
            Next::Over => prop_assert_eq!(limit, Some(0)),
            Next::Again(until) => {
                prop_assert!(outside);
                prop_assert_eq!(until, limit.map(|limit| now.wrapping_add(limit)));
                // (やり直しは、持ち越した期限を延ばさない)
                let again = next(Idle { now: now.wrapping_add(later), until, limit, input, outside });
                let over = until.is_some_and(|until| now.wrapping_add(later) >= until);
                prop_assert_eq!(again, if over { Next::Over } else { Next::Again(until) });
            }
            Next::Input(left) => {
                prop_assert!(input && !outside);
                prop_assert_eq!(left, limit);
            }
            Next::Sleep(until) => prop_assert_eq!(Some(until), limit.map(|limit| now.wrapping_add(limit))),
            Next::Endless => prop_assert!(limit.is_none() && !input && !outside),
        }
    }
}
