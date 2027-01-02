use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Rwlock, Taken};

#[derive(Clone, Copy, Debug)]
enum Step {
    Read,
    Write,
    Release,
}

proptest! {
    #[test]
    fn what_is_written_reads_back(readers in any::<u64>(), writer in any::<u64>(), waiting in any::<u64>()) {
        let lock = Rwlock { readers, writer, waiting };
        prop_assert_eq!(Rwlock::read(&lock.written()), Some(lock));
    }

    /// 誰が何を持つかを数える別の書き方と比べる。読み手は何度でも持てる。
    #[test]
    fn locks_exclude_each_other(steps in prop::collection::vec((1_u64..4, prop_oneof![Just(Step::Read), Just(Step::Write), Just(Step::Release)]), 0..60)) {
        let mut lock = Rwlock::default();
        let mut reading: BTreeMap<u64, u64> = BTreeMap::new();
        let mut writing: Option<u64> = None;
        let mut queued: Option<u64> = None;
        for (me, step) in steps {
            match step {
                Step::Read if writing != Some(me) => {
                    let taken = lock.read_by(me);
                    if writing.is_none() && queued.is_none() {
                        let held = reading.entry(me).or_default();
                        *held = held.saturating_add(1);
                        let Taken::Held(next) = taken else { return Err(TestCaseError::fail("read")) };
                        lock = next;
                    } else {
                        prop_assert_eq!(taken, Taken::Wait(lock));
                    }
                }
                Step::Write if writing != Some(me) => match lock.write_by(me) {
                    Taken::Held(next) => {
                        prop_assert!(writing.is_none() && reading.is_empty());
                        (writing, queued, lock) = (Some(me), None, next);
                    }
                    Taken::Wait(next) => {
                        prop_assert!(writing.is_some() || !reading.is_empty());
                        (queued, lock) = (Some(me), next);
                    }
                    Taken::Again => return Err(TestCaseError::fail("again")),
                },
                Step::Read => prop_assert_eq!(lock.read_by(me), Taken::Again),
                Step::Write => prop_assert_eq!(lock.write_by(me), Taken::Again),
                // (自分の分が無い読み手は解かない)
                Step::Release if writing == Some(me) => {
                    (writing, lock) = (None, lock.released(me).unwrap());
                }
                Step::Release => {
                    let Some(held) = reading.get_mut(&me) else { continue };
                    *held = held.saturating_sub(1);
                    if *held == 0 {
                        reading.remove(&me);
                    }
                    lock = lock.released(me).unwrap();
                }
            }
            prop_assert_eq!(lock.writer, writing.unwrap_or(0));
            prop_assert_eq!(lock.readers, reading.values().sum::<u64>());
            prop_assert_eq!(lock.free(), writing.is_none() && reading.is_empty());
        }
        if writing.is_none() && reading.is_empty() {
            prop_assert_eq!(lock.released(1), None);
        }
    }
}
