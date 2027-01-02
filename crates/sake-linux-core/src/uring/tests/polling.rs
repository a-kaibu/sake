//! 使えるのを待つ要求と取り消しの欄の判断と、待っている要求の取り出し方。

use std::convert::Infallible;

use proptest::prelude::*;

use crate::uring::{Completion, Criteria, Entry, Fired, MORE, Operation, Poll, Polls, Repeating, Repoll, Verdict, Woke, judge};

fn entry(opcode: u8, length: u32, operation_flags: u32, offset: u64) -> Entry {
    Entry { opcode, flags: 0, priority: 0, descriptor: 5, offset, address: 77, length, operation_flags, user_data: 9, buffer_index: 0, personality: 0, file_index: 0, address3: 0 }
}

fn perform(operation: Operation) -> Verdict {
    Verdict::Perform { operation, user_data: 9, quiet: false, fixed: false }
}

const REFUSED: Verdict = Verdict::Refused(Completion { user_data: 9, result: -22, flags: 0, chain: None, hidden: false });

proptest! {
    #[test]
    fn poll_requests_read_their_fields(length in 0_u32..16, operation_flags in prop_oneof![Just(0_u32), any::<u32>()], offset in prop_oneof![Just(0_u64), any::<u64>()], address in prop_oneof![Just(0_u64), Just(77_u64)]) {
        let events = u16::try_from(operation_flags % (1 << 16)).unwrap();
        let add = Entry { address, ..entry(6, length, operation_flags, offset) };
        let expected = if offset != 0 || address != 0 || length > 1 {
            REFUSED
        } else {
            perform(Operation::Poll { descriptor: 5, events, repeating: length == 1 })
        };
        prop_assert_eq!(judge(&add), expected);
        let expected = if length > 7 || length == 1 || (length & 4 == 0 && offset != 0) || (length & 2 == 0 && operation_flags != 0) {
            REFUSED
        } else {
            let update = (length != 0).then_some(Repoll { events: (length & 2 != 0).then_some(events), user_data: (length & 4 != 0).then_some(offset) });
            perform(Operation::PollRemove { target: 77, update })
        };
        prop_assert_eq!(judge(&entry(7, length, operation_flags, offset)), expected);
    }

    #[test]
    fn cancel_requests_read_their_fields(flags in prop_oneof![0_u32..64, any::<u32>()], offset in prop_oneof![Just(0_u64), Just(1)], length in 0_u32..300) {
        let expected = if offset != 0 || flags > 63 || (flags & 4 != 0 && flags & (2 | 32) != 0) {
            REFUSED
        } else {
            let by_data = flags & 4 == 0 && (flags & (2 | 32) == 0 || flags & 16 != 0);
            perform(Operation::Cancel(Criteria {
                user_data: by_data.then_some(77),
                descriptor: (flags & 2 != 0).then_some(5),
                opcode: (flags & 32 != 0).then_some(u8::try_from(length % 256).unwrap()),
                all: flags & 5 != 0,
                fixed: flags & 8 != 0,
            }))
        };
        prop_assert_eq!(judge(&entry(14, length, flags, offset)), expected);
    }

    #[test]
    fn polls_are_taken_newest_first(events in proptest::collection::vec(0_u16..4, 0..8), happened in 0_u16..4, quiet in any::<bool>()) {
        let mut polls = Polls::default();
        for (at, &events) in events.iter().enumerate() {
            polls.arm(Poll { user_data: u64::try_from(at).unwrap(), events, description: 1, held: true, quiet, chain: None, thread: 7, orphaned: false, then: None, repeating: None });
        }
        prop_assert_eq!(polls.is_empty(), events.is_empty());
        let newest: Vec<u64> = polls.newest_first().map(|poll| poll.user_data).collect();
        prop_assert!(newest.windows(2).all(|pair| pair[0] > pair[1]));
        let mut taken = polls.clone();
        prop_assert_eq!(taken.take(|_| true).map(|poll| poll.user_data), newest.first().copied());
        let fired = polls.fire(u32::MAX, |poll| Ok::<Option<Woke>, Infallible>(Some(Woke { events: poll.events & happened, stirred: true }))).unwrap();
        let woken: Vec<u64> = newest.iter().copied().filter(|&at| events[usize::try_from(at).unwrap()] & happened != 0).collect();
        prop_assert_eq!(fired.iter().map(|fired| fired.poll.user_data).collect::<Vec<_>>(), woken);
        for Fired { poll, answer, ended } in fired {
            prop_assert!(ended);
            let result = i32::from(poll.events & happened);
            prop_assert_eq!(answer, (!quiet).then_some(Completion { user_data: poll.user_data, result, flags: 0, chain: None, hidden: false }));
            prop_assert_eq!(poll.canceled(), Completion { user_data: poll.user_data, result: -125, flags: 0, chain: None, hidden: false });
        }
        prop_assert!(polls.newest_first().all(|poll| poll.events & happened == 0));
    }

    #[test]
    fn repeating_polls_stay_while_there_is_room(count in 0_usize..6, room in 0_u32..6, of_ring in any::<bool>(), stirred in any::<bool>()) {
        let mut polls = Polls::default();
        for at in 0..count {
            let repeating = Some(Repeating { serial: i32::try_from(at).unwrap(), of_ring });
            polls.arm(Poll { user_data: u64::try_from(at).unwrap(), events: 1, description: 1, held: true, quiet: false, chain: Some(3), thread: 7, orphaned: false, then: None, repeating });
        }
        prop_assert!(polls.fire(room, |_| Ok::<Option<Woke>, Infallible>(None)).unwrap().is_empty());
        let mut waiting = count;
        for _ in 0..3 {
            let fired = polls.fire(room, |_| Ok::<Option<Woke>, Infallible>(Some(Woke { events: 1, stirred }))).unwrap();
            prop_assert_eq!(fired.len(), waiting);
            let kept = if of_ring && stirred { 0 } else { waiting.min(usize::try_from(room).unwrap()) };
            for (at, fired) in fired.iter().enumerate() {
                let answer = fired.answer.unwrap();
                let stays = at < kept;
                prop_assert_eq!(answer.flags, if stays { MORE } else { 0 });
                prop_assert_eq!(answer.chain, (!stays).then_some(3));
                prop_assert_eq!(fired.ended, !stays);
            }
            waiting = kept;
            prop_assert_eq!(polls.newest_first().count(), waiting);
        }
    }
}
