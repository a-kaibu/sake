//! 名前空間ごとの表の性質。

use proptest::prelude::*;

use super::Spaces;
use crate::ipc::shm::{Change, MOST_SEGMENTS, Opening, Visit};
use crate::ipc::{Caller, Get, PRIVATE, sem};
use crate::userns::Global;
use crate::userns::places::{Place, Renumbering};
use crate::userns::table::Fork;

const CALLER: Caller = Caller { user: Global::new(1000), group: Global::new(1000), capable: false };
const BY: Visit = Visit { process: 2, time: 0 };

fn open(spaces: &mut Spaces, thread: u32, key: u32) -> u32 {
    let opening = Opening { get: Get { key, flags: 0o1600, most: MOST_SEGMENTS }, size: 4096, memory: 1 << 20, backing: spaces.next_backing() };
    spaces.of_mut(thread).segments.open(opening, CALLER, BY).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_new_space_is_empty(key in 1_u32..) {
        let mut spaces = Spaces::default();
        let outside = open(&mut spaces, 1, key);
        spaces.fork(Fork { parent: 1, child: 2 });
        spaces.create(2, Place::INITIAL);
        prop_assert!(spaces.of(2).segments.is_empty());
        let inside = open(&mut spaces, 2, key);
        prop_assert_eq!(inside, outside);
        prop_assert_ne!(spaces.of(2).segments.backing(inside), spaces.of(1).segments.backing(outside));
        prop_assert_eq!(spaces.of(1).segments.count(), 1);
    }

    #[test]
    fn the_last_member_takes_the_segments(attached in any::<bool>()) {
        let mut spaces = Spaces::default();
        spaces.create(2, Place::INITIAL);
        spaces.fork(Fork { parent: 2, child: 3 });
        let id = open(&mut spaces, 2, 7);
        let backing = spaces.of(2).segments.backing(id).unwrap();
        if attached {
            let opened = [(backing, Change { opened: 1, closed: 0 })];
            prop_assert!(spaces.settle(&opened, BY).is_empty());
        }
        spaces.leave(2);
        prop_assert!(!spaces.orphaned() && spaces.reap(&[]).is_empty());
        spaces.leave(3);
        prop_assert!(spaces.orphaned());
        let gone = spaces.reap(&[]);
        prop_assert!(!spaces.orphaned());
        if attached {
            prop_assert!(gone.is_empty());
            let closed = [(backing, Change { opened: 0, closed: 1 })];
            prop_assert_eq!(spaces.settle(&closed, BY), vec![backing]);
        } else {
            prop_assert_eq!(gone, vec![backing]);
        }
    }

    #[test]
    fn an_opened_space_outlives_its_members(opened: bool, key in 1_u32..) {
        let mut spaces = Spaces::default();
        spaces.create(2, Place::INITIAL);
        let number = spaces.number(2).unwrap();
        let id = open(&mut spaces, 2, key);
        let backing = spaces.of(2).segments.backing(id).unwrap();
        spaces.leave(2);
        let held: &[u32] = if opened { &[number] } else { &[] };
        prop_assert_eq!(spaces.reap(held), if opened { vec![] } else { vec![backing] });
        spaces.join(3, Some(number));
        // (開いている間は戻れて中のものがあり、消した名前空間には戻れない)
        prop_assert_eq!(spaces.number(3), opened.then_some(number));
        prop_assert_eq!(spaces.of(3).segments.count(), u64::from(opened));
        spaces.join(3, None);
        prop_assert_eq!(spaces.number(3), None);
    }

    #[test]
    fn a_renumbered_thread_keeps_its_space(former in 3_u32..100) {
        let mut spaces = Spaces::default();
        spaces.create(former, Place::INITIAL);
        let number = spaces.number(former);
        spaces.renumber(Renumbering { from: former, to: 2 });
        prop_assert_eq!(spaces.number(2), number);
        prop_assert_eq!(spaces.number(former), None);
        prop_assert_eq!(spaces.owner_numbered(number.unwrap()), Some(spaces.owner(2)));
        spaces.renumber(Renumbering { from: former, to: 2 });
        prop_assert_eq!(spaces.number(2), None);
    }

    #[test]
    fn waits_and_undos_are_dropped_in_every_space(inside in any::<bool>()) {
        let mut spaces = Spaces::default();
        if inside {
            spaces.create(2, Place::INITIAL);
        }
        let id = spaces.of_mut(2).semaphores.open(Get { key: PRIVATE, flags: 0o600, most: 1 }, 1, CALLER, 1).unwrap();
        let member = sem::Member { set: id, number: 0 };
        let by = sem::Actor { thread: 2, process: 2, caller: CALLER, time: 1 };
        let give = sem::Operation { number: 0, change: 1, flags: 0o10000 };
        prop_assert_eq!(spaces.of_mut(2).semaphores.operate(sem::Operating { set: id, operations: vec![give] }, by), Ok(sem::Applied::Done));
        let zero = sem::Operation { number: 0, change: 0, flags: 0 };
        prop_assert_eq!(spaces.of_mut(2).semaphores.operate(sem::Operating { set: id, operations: vec![zero] }, by), Ok(sem::Applied::Waits));
        spaces.forget_waiting(2);
        prop_assert_eq!(spaces.of(2).semaphores.one(member, sem::Command::WaitingZero, CALLER, crate::pidns::View::INITIAL), Ok(0));
        spaces.exit_semaphores(2, 5);
        prop_assert_eq!(spaces.of(2).semaphores.one(member, sem::Command::Value, CALLER, crate::pidns::View::INITIAL), Ok(0));
    }
}
