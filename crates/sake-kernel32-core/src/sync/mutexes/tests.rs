use kome::{InstanceId, Kernel, Limits, ObjectId, PageSize, AddrWidth, SignalMode, SignalSpec};
use proptest::prelude::*;

use super::Mutexes;
use crate::wait::mutex::Mutex;

fn signals(count: usize) -> Vec<ObjectId> {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    let process = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0;
    (0..count).map(|_| kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)).unwrap()).collect()
}

proptest! {
    #[test]
    fn added_mutexes_get_new_keys(count in 1usize..6) {
        let mut mutexes = Mutexes::default();
        let mut keys = Vec::new();
        for signal in signals(count) {
            let key = mutexes.add(Mutex::new(signal, None)).unwrap();
            prop_assert!(!keys.contains(&key));
            prop_assert_eq!(mutexes.get(key).map(Mutex::signal), Some(signal));
            prop_assert!(mutexes.get_mut(key).is_some());
            keys.push(key);
        }
        for key in keys {
            mutexes.remove(key);
            prop_assert!(mutexes.get(key).is_none());
        }
    }

    #[test]
    fn a_waiter_that_left_is_not_counted(waiters in 0u32..5) {
        let mut mutexes = Mutexes::default();
        let signal = signals(1)[0];
        let key = mutexes.add(Mutex::new(signal, None)).unwrap();
        for _ in 0..waiters {
            prop_assert!(mutexes.get_mut(key).unwrap().enter_wait().is_some());
        }
        for _ in 0..waiters {
            prop_assert_eq!(mutexes.left_waiting(key), Ok(()));
        }
        prop_assert!(!mutexes.get(key).unwrap().waited());
        prop_assert!(mutexes.left_waiting(key).is_err());
        mutexes.remove(key);
        prop_assert_eq!(mutexes.left_waiting(key), Ok(()));
    }

    #[test]
    fn an_ended_thread_abandons_what_it_held(owners in prop::collection::vec(prop::option::of(0u32..3), 1..6), alive in any::<bool>(), drop_first in any::<bool>()) {
        let mut mutexes = Mutexes::default();
        let all = signals(owners.len());
        let keys: Vec<_> = owners.iter().zip(&all).map(|(owner, signal)| mutexes.add(Mutex::new(*signal, *owner)).unwrap()).collect();
        let held: Vec<_> = keys.iter().zip(&all).zip(&owners).filter(|(_, owner)| **owner == Some(1)).map(|((key, signal), _)| (*key, *signal)).collect();
        let now = mutexes.abandon(1, alive);
        prop_assert_eq!(now.clone(), if alive { held.iter().map(|(_, signal)| *signal).collect() } else { Vec::new() });
        for (key, _) in &held {
            prop_assert!(!mutexes.get(*key).unwrap().held_by(1));
        }
        let mut left = if alive { Vec::new() } else { held.clone() };
        if drop_first && !left.is_empty() {
            mutexes.remove(left.remove(0).0);
        }
        prop_assert_eq!(mutexes.take_orphans(), left);
        prop_assert_eq!(mutexes.take_orphans(), Vec::new());
    }
}
