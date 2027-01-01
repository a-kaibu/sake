use proptest::prelude::*;

use super::{Id, Joined, Refused, Stack, Threads};

proptest! {
    #[test]
    fn a_value_is_joined_once(value: u64, base: u64, size: u64, other in 3_u64..9) {
        let (main, thread) = (Id(1), Id(2));
        let mut threads = Threads::default();
        let stack = Stack { base, size };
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
        threads.add(Id(added), Stack { base: 0, size: 0 });
        proptest::prop_assert!(threads.created(Id(added)));
        proptest::prop_assert_eq!(threads.created(Id(other)), other == added);
    }
}

#[test]
fn a_detached_stack_is_given_back_once() {
    let (first, second, third) = (Id(2), Id(3), Id(4));
    let stack = Stack { base: 0x1000, size: 0x2000 };
    let mut threads = Threads::default();
    assert_eq!([threads.detach(Id::default()), threads.detach(Id::default())], [Ok(None), Err(Refused::Detached)]);
    threads.add(first, stack);
    assert_eq!(threads.detach(first), Ok(None));
    assert_eq!(threads.detach(first), Err(Refused::Detached));
    assert_eq!(threads.join(second, first), Err(Refused::Detached));
    assert_eq!(threads.finish(first, 0), Some(stack));
    assert_eq!(threads.detach(first), Err(Refused::NoThread));
    threads.add(second, stack);
    assert_eq!(threads.finish(second, 0), None);
    assert_eq!(threads.detach(second), Ok(Some(stack)));
    threads.add(third, stack);
    assert_eq!(threads.join(second, third), Ok(Joined::Running));
    assert_eq!(threads.detach(third), Err(Refused::Taken));
}

proptest! {
    /// 切り離しと終わりのどちらが先でも、スタックは一度だけ返り、二度めの切り離しは断る。
    #[test]
    fn a_detached_stack_is_given_back_in_either_order(base: u64, size: u64, value: u64, over_first: bool) {
        let (thread, stack) = (Id(2), Stack { base, size });
        let mut threads = Threads::default();
        threads.add(thread, stack);
        let given = if over_first {
            prop_assert_eq!(threads.finish(thread, value), None);
            threads.detach(thread)
        } else {
            prop_assert_eq!(threads.detach(thread), Ok(None));
            Ok(threads.finish(thread, value))
        };
        prop_assert_eq!(given, Ok(Some(stack)));
        prop_assert_eq!(threads.detach(thread), Err(Refused::NoThread));
    }
}
