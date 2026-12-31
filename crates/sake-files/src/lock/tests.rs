use proptest::prelude::*;

use super::{Lock, Locked, Locks};

pub(super) fn wanted() -> impl Strategy<Value = Option<Lock>> {
    prop_oneof![Just(None), Just(Some(Lock::Shared)), Just(Some(Lock::Exclusive))]
}

proptest! {
    // どんな順に頼んでも、独り占めの鍵のあるファイルを他の持ち主が持つことは無く、取れたと答えた鍵は持っている。
    #[test]
    fn set_and_forget_keep_exclusive_locks_alone(steps in proptest::collection::vec((0_u32..2, 0_u64..3, wanted(), any::<bool>()), 0..40)) {
        let mut locks = Locks::default();
        for (file, holder, lock, gone) in steps {
            let file = Locked::Port(file);
            if gone {
                locks.forget(file, holder);
                prop_assert!(!locks.0.contains_key(&(file, holder)));
            } else {
                let others: Vec<Lock> = locks.0.iter().filter(|(key, _)| key.0 == file && key.1 != holder).map(|(_, held)| *held).collect();
                let allowed = lock.is_none_or(|lock| others.iter().all(|held| lock == Lock::Shared && *held == Lock::Shared));
                prop_assert_eq!(locks.set(file, holder, lock), allowed);
                prop_assert_eq!(locks.0.get(&(file, holder)).copied(), if allowed { lock } else { None });
            }
        }
    }
}
