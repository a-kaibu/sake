//! 共有の資源のハンドルと錠の性質。
use super::{Acquired, Handles, Mutex, NotHeld, Shares};
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_handle_finds_its_target(targets in proptest::collection::vec(0u8..8, 0..16), other: u32) {
        let mut handles = Handles::default();
        let given: Vec<u32> = targets.iter().map(|target| handles.give(*target).unwrap()).collect();
        for (target, handle) in targets.iter().zip(&given) {
            prop_assert_eq!(handles.find(*handle), Some(*target));
            prop_assert_eq!(handle & 0xC000_0003, 0x4000_0002);
            prop_assert_eq!(handles.give(*target), Some(*handle));
        }
        prop_assert_eq!(handles.find(other).is_some(), given.contains(&other));
    }

    #[test]
    fn shares_live_as_long_as_their_keys(targets in proptest::collection::vec(any::<u8>(), 0..16), alive in any::<u16>()) {
        let mut shares = Shares::default();
        for (key, target) in (0u8..).zip(&targets) {
            shares.add(key, *target);
        }
        let gone = shares.closed(|key| alive >> key & 1 == 1);
        let expected: Vec<u8> = (0u8..).zip(&targets).filter(|(key, _)| alive >> key & 1 == 0).map(|(_, target)| *target).collect();
        prop_assert_eq!(gone, expected);
        for (key, target) in (0u8..).zip(&targets) {
            prop_assert_eq!(shares.find(key), (alive >> key & 1 == 1).then_some(*target));
        }
    }

    #[test]
    fn a_mutex_has_one_holder(steps in proptest::collection::vec((0u8..4, 0u8..3, 0u64..3), 0..40)) {
        let mut mutex: Mutex<u8, u8> = Mutex::default();
        let mut key = 0;
        let mut holder = None;
        let mut queue: Vec<(u8, u64)> = Vec::new();
        for (what, who, asked) in steps {
            match what {
                0 => {
                    let expected = if holder == Some(who) {
                        Acquired::Again
                    } else if holder.is_none() && key == asked {
                        holder = Some(who);
                        Acquired::Taken
                    } else {
                        Acquired::Busy
                    };
                    prop_assert_eq!(mutex.acquire(who, asked), expected);
                }
                1 => {
                    let expected = if holder == Some(who) {
                        key = asked;
                        let next = queue.iter().position(|(_, wanted)| *wanted == asked).map(|at| queue.remove(at).0);
                        holder = next;
                        Ok(next)
                    } else {
                        Err(NotHeld)
                    };
                    prop_assert_eq!(mutex.release(who, asked), expected);
                }
                2 => {
                    if !queue.iter().any(|(waiting, _)| *waiting == who) {
                        mutex.wait(who, who, asked);
                        queue.push((who, asked));
                    }
                }
                _ => {
                    let waited = queue.iter().any(|(waiting, _)| *waiting == who);
                    queue.retain(|(waiting, _)| *waiting != who);
                    prop_assert_eq!(mutex.forget(who), waited);
                }
            }
            prop_assert_eq!(mutex.holds(who), holder == Some(who));
        }
    }
}
