use proptest::prelude::*;

use super::{Extent, Lock, Locked, Owner, Records, splice};
use crate::lock::tests::wanted;
use crate::store::InMemory;
use crate::{Files, Identity, Process, RecordOwner, Rules, Start, Taken, Time, Wanted};

fn extent() -> impl Strategy<Value = Extent> {
    (0_u64..24, 0_u64..8).prop_map(|(first, more)| Extent { first, last: first.saturating_add(more) })
}

fn at(ranges: &[(Extent, Lock)], byte: u64) -> Option<Lock> {
    ranges.iter().find(|(held, _)| held.first <= byte && byte <= held.last).map(|(_, lock)| *lock)
}

proptest! {
    // 範囲の操作は、バイトごとに書き換えたのと同じで、範囲は重ならず、同じ種類は隣り合わない。
    #[test]
    fn splice_is_bytewise_writing(steps in proptest::collection::vec((extent(), wanted()), 0..20)) {
        let mut ranges = Vec::new();
        let mut bytes = [None; 40];
        for (extent, lock) in steps {
            splice(&mut ranges, extent, lock);
            for byte in extent.first..=extent.last {
                bytes[usize::try_from(byte).unwrap()] = lock;
            }
            for (byte, expected) in (0_u64..).zip(bytes.iter()) {
                prop_assert_eq!(at(&ranges, byte), *expected);
            }
            for pair in ranges.windows(2) {
                prop_assert!(pair[0].0.last < pair[1].0.first);
                prop_assert!(pair[0].1 != pair[1].1 || pair[0].0.last.saturating_add(1) < pair[1].0.first);
            }
        }
    }

    // ぶつからないときだけ置けば、独り占めのバイトを他の持ち主は持たない。自分の鍵は自分とぶつからない。
    #[test]
    fn set_after_conflict_keeps_exclusive_bytes_alone(steps in proptest::collection::vec((0_u64..3, extent(), wanted()), 0..30)) {
        let mut records = Records::new();
        let file = Locked::Anonymous;
        for (owner, extent, lock) in steps {
            let owner = Owner::Open(owner);
            if let Some(lock) = lock {
                if records.conflict(file, owner, (extent, lock)).is_some() {
                    continue;
                }
                records.set(file, (owner, None), (extent, Some(lock)));
                prop_assert_eq!(records.own(file, owner, extent).map(|found| found.lock), Some(lock));
            } else {
                records.set(file, (owner, None), (extent, None));
                prop_assert_eq!(records.own(file, owner, extent), None);
            }
            for holding in records.files.get(&file).into_iter().flatten() {
                for &(held, kind) in &holding.ranges {
                    if kind == Lock::Exclusive {
                        prop_assert!(records.conflict(file, holding.owner, (held, Lock::Shared)).is_none());
                    }
                }
            }
        }
        for owner in 0..3 {
            records.forget(file, Owner::Open(owner));
        }
        prop_assert!(records.files.is_empty());
    }

    // 待ちの輪ができる待ちだけを断る。
    #[test]
    fn wait_refuses_cycles(chain in 1_u64..6) {
        let mut records = Records::new();
        for waiter in 0..chain {
            prop_assert!(records.wait(waiter, Owner::Table(waiter.saturating_add(1))));
        }
        prop_assert!(!records.wait(chain, Owner::Table(0)));
        records.stop_waiting(0);
        prop_assert!(records.wait(chain, Owner::Table(0)));
    }
}

fn files() -> Files<InMemory> {
    let owner = Identity { user: 7, group: 8 };
    let start = Start { process: Process(2), identity: owner, root: owner, mode: 0o755, mask: 0o022, descriptors: 8, now: Time { seconds: 0, nanos: 0 } };
    Files::new(Rules::LINUX, start, InMemory::new(1 << 20))
}

proptest! {
    // パイプの両側は同じ inode の別の開いたもの: 一方で取れた鍵は他方から見えて、ぶつかる鍵は取れず、閉じれば消える。
    #[test]
    fn open_locks_are_seen_from_the_other_end(extent in extent(), other in extent(), first in wanted(), second in wanted()) {
        let mut files = files();
        let (read, write) = files.pipe().unwrap();
        let by = RecordOwner::Open;
        prop_assert_eq!(files.record_set(read, Wanted { by, extent, lock: first }, false).unwrap(), Taken::Done);
        let asked = Wanted { by, extent: other, lock: second };
        let clashes = first.is_some_and(|first| second.is_some_and(|second| first == Lock::Exclusive || second == Lock::Exclusive)) && extent.overlaps(other);
        prop_assert_eq!(files.record_found(write, asked).unwrap().is_some() && second.is_some(), first.is_some() && second.is_some() && extent.overlaps(other) && clashes);
        let taken = files.record_set(write, asked, false).unwrap();
        prop_assert_eq!(taken, if clashes { Taken::Busy } else { Taken::Done });
        files.close(read).unwrap();
        prop_assert_eq!(files.record_set(write, asked, false).unwrap(), Taken::Done);
    }
}
