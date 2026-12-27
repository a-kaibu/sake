use proptest::prelude::*;

use super::{Id, Joined, Refused, Threads};

proptest! {
    #[test]
    fn a_value_is_joined_once(value: u64, stack: u64, other in 3_u64..9) {
        let (main, thread) = (Id(1), Id(2));
        let mut threads = Threads::default();
        threads.add(thread, stack);
        prop_assert_eq!(threads.join(thread, thread), Err(Refused::Itself));
        prop_assert_eq!(threads.join(main, thread), Ok(Joined::Running));
        prop_assert_eq!(threads.join(Id(other), thread), Err(Refused::Taken));
        threads.finish(thread, value);
        prop_assert_eq!(threads.join(main, thread), Ok(Joined::Over { value, stack }));
        prop_assert_eq!(threads.join(main, thread), Err(Refused::NoThread));
    }
}

proptest::proptest! {
    /// 足したスレッドだけが、最初のスレッドの後に作ったもの。
    #[test]
    fn only_added_threads_are_created(added: u64, other: u64) {
        let mut threads = Threads::default();
        threads.add(Id(added), 0);
        proptest::prop_assert!(threads.created(Id(added)));
        proptest::prop_assert_eq!(threads.created(Id(other)), other == added);
    }
}
