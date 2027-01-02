//! `IOSQE_IO_DRAIN` の性質。

use std::collections::VecDeque;

use proptest::prelude::*;

use crate::uring::{Admission, Backlog, Barrier, Drains, Draining, Finished, Entry, Position};

fn entry(flags: u8) -> Entry {
    Entry { opcode: 0, flags, priority: 0, descriptor: 0, offset: 0, address: 0, length: 0, operation_flags: 0, user_data: 0, buffer_index: 0, personality: 0, file_index: 0, address3: 0 }
}

proptest! {
    // 手本は言葉の通り: 待つ要求は前の全てが終わってから始まり、後の要求はそれより先に始まらず、どれもいつかは始まる。
    #[test]
    fn drained_requests_start_after_all_before_them(marks in proptest::collection::vec(any::<bool>(), 1..12), order in proptest::collection::vec(any::<u8>(), 12)) {
        let (mut draining, mut held) = (Draining::default(), VecDeque::<(usize, Barrier)>::new());
        let (mut started, mut running, mut finished) = (Vec::new(), Vec::new(), Finished::default());
        let mut ended = 0_usize;
        for (index, &marked) in marks.iter().enumerate() {
            let admission = draining.take(&entry(if marked { 2 } else { 0 }), Position::Head);
            let Admission::Admitted(drains) = admission else { panic!("断られた") };
            prop_assert_eq!(drains == Drains::Yes, marked);
            let backlog = if held.is_empty() { Backlog::Empty } else { Backlog::Waiting };
            if let Some(barrier) = draining.hold(1, drains, backlog, finished) {
                held.push_back((index, barrier));
            } else {
                started.push(index);
                running.push(index);
            }
        }
        for &pick in order.iter().cycle() {
            while held.front().is_some_and(|(_, barrier)| barrier.open(finished)) {
                let (index, _) = held.pop_front().unwrap();
                if marks[index] {
                    prop_assert_eq!(ended, index);
                }
                started.push(index);
                running.push(index);
            }
            if running.is_empty() {
                break;
            }
            running.remove(usize::from(pick).checked_rem(running.len()).unwrap());
            finished = finished.another();
            ended = ended.wrapping_add(1);
        }
        prop_assert_eq!(started, (0..marks.len()).collect::<Vec<_>>());
    }

    #[test]
    fn skipped_answers_disable_draining(before in proptest::collection::vec(0_u8..4, 0..6)) {
        let mut draining = Draining::default();
        let mut skipped = false;
        for pick in before {
            let flags = [0, 2, 64, 4][usize::from(pick)];
            let admission = draining.take(&entry(flags), Position::Head);
            prop_assert_eq!(admission == Admission::Refused, flags == 2 && skipped);
            skipped |= flags == 64;
        }
    }
}
