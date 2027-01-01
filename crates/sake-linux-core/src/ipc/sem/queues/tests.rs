//! 待つ操作と、戻す量の性質。

use crate::userns::Global;
use proptest::prelude::*;

use super::*;

const OWNER: Caller = Caller { user: Global::new(1000), group: Global::new(1000), capable: false };
const UNDO: u16 = 0o10000;

fn by(thread: u32) -> Actor {
    Actor { thread, process: thread, caller: OWNER, time: 5 }
}

fn queues(count: u32) -> (Queues, u32) {
    let mut queues = Queues::default();
    let id = queues.open(Get { key: 7, flags: 0o1600, most: 4 }, count, OWNER, 1).unwrap();
    (queues, id)
}

fn change(set: u32, number: u16, change: i16, flags: u16) -> Operating {
    Operating { set, operations: vec![Operation { number, change, flags }] }
}

fn value(queues: &Queues, id: u32) -> u16 {
    queues.table.get(id).unwrap().object.semaphores[0].value
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 値が足りるようになると、待っている操作は先から進み、残りの値は負にならない。
    #[test]
    fn waiting_operations_go_in_order(taken in prop::collection::vec(1_i16..4, 1..6), given in 1_i16..12) {
        let (mut queues, id) = queues(2);
        prop_assert_eq!(queues.open(Get { key: 7, flags: 0, most: 4 }, 3, OWNER, 1), Err(Errno::Invalid));
        prop_assert_eq!(queues.open(Get { key: 7, flags: 0, most: 4 }, 2, OWNER, 1), Ok(id));
        for (thread, &amount) in (10..).zip(&taken) {
            prop_assert_eq!(queues.operate(change(id, 0, amount.saturating_neg(), 0), by(thread)), Ok(Applied::Waits));
        }
        prop_assert_eq!(queues.operate(change(id, 2, 1, 0), by(1)), Err(Errno::TooLarge));
        prop_assert_eq!(queues.operate(change(id, 0, given, 0), by(1)), Ok(Applied::Done));
        let mut left = i32::from(given);
        for (thread, &amount) in (10..).zip(&taken) {
            let fits = i32::from(amount) <= left;
            if fits {
                left = left.saturating_sub(i32::from(amount));
            }
            prop_assert_eq!(queues.answered(thread), fits.then_some(Ok(())));
        }
        prop_assert_eq!(i32::from(value(&queues, id)), left);
    }

    /// 消した組を待っていた呼び出しは EIDRM。待つのをやめた呼び出しは進まない。
    #[test]
    fn removed_sets_answer_their_waiters(forgotten: bool) {
        let (mut queues, id) = queues(1);
        prop_assert_eq!(queues.operate(change(id, 0, -1, 0), by(2)), Ok(Applied::Waits));
        prop_assert_eq!(queues.operate(change(id, 0, -1, 0), by(3)), Ok(Applied::Waits));
        if forgotten {
            queues.forget(2);
        }
        prop_assert_eq!(queues.remove(id, Caller { user: Global::new(5), group: Global::new(5), capable: false }), Err(Errno::NotPermitted));
        prop_assert_eq!(queues.remove(id, OWNER), Ok(()));
        prop_assert_eq!(queues.answered(2), (!forgotten).then_some(Err(Errno::Removed)));
        prop_assert_eq!(queues.answered(3), Some(Err(Errno::Removed)));
    }

    /// 終わると `SEM_UNDO` の分が戻り、待っていた操作が進む。
    #[test]
    fn exits_give_back_what_was_taken(start in 1_i16..100, taken in 1_i16..100) {
        prop_assume!(taken <= start);
        let (mut queues, id) = queues(1);
        queues.operate(change(id, 0, start, 0), by(1)).unwrap();
        prop_assert_eq!(queues.operate(change(id, 0, taken.saturating_neg(), UNDO), by(2)), Ok(Applied::Done));
        prop_assert_eq!(queues.operate(change(id, 0, start.saturating_neg(), 0), by(3)), Ok(Applied::Waits));
        queues.exit(2, 9);
        prop_assert_eq!(queues.answered(3), Some(Ok(())));
        prop_assert_eq!(value(&queues, id), 0);
        prop_assert!(queues.undo.is_empty());
    }
}
