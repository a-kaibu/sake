//! 操作の並びの性質。

use proptest::prelude::*;

use super::*;

fn operation() -> impl Strategy<Value = Operation> {
    (0_u16..3, -3_i16..4, prop_oneof![Just(0), Just(NOWAIT), Just(UNDO)]).prop_map(|(number, change, flags)| Operation { number, change, flags })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 操作は順に足し、進めない操作があれば何も変えない。
    #[test]
    fn operations_apply_all_or_nothing(start in prop::collection::vec(0_u16..4, 3), operations in prop::collection::vec(operation(), 1..5)) {
        let mut set = Set::new(3, 1);
        for (semaphore, value) in set.semaphores.iter_mut().zip(&start) {
            semaphore.value = *value;
        }
        let mut values: Vec<i32> = start.iter().copied().map(i32::from).collect();
        let mut stops = None;
        for operation in &operations {
            let value = &mut values[usize::from(operation.number)];
            let next = value.saturating_add(operation.change.into());
            if next < 0 || operation.change == 0 && next != 0 {
                stops = Some(*operation);
                break;
            }
            *value = next;
        }
        let tried = set.tried(&operations, 9);
        match stops {
            Some(operation) if operation.flags == NOWAIT => prop_assert_eq!(tried, Err(Errno::Again)),
            Some(operation) => prop_assert_eq!(tried, Ok(Tried::Blocked(operation))),
            None => {
                let Ok(Tried::Done(done)) = tried else { return Err(TestCaseError::fail("進めるはず")) };
                prop_assert_eq!(done.iter().map(|semaphore| i32::from(semaphore.value)).collect::<Vec<_>>(), values);
            }
        }
        let [a, b] = operations[0].number.to_le_bytes();
        let [c, d] = operations[0].change.to_le_bytes();
        let [e, f] = operations[0].flags.to_le_bytes();
        prop_assert_eq!(Operation::read(&[a, b, c, d, e, f]), Ok(operations[0]));
        prop_assert_eq!(operations[0].alters(), operations[0].change != 0);
        prop_assert_eq!(operations[0].undone(), if operations[0].flags == UNDO { i32::from(operations[0].change).saturating_neg() } else { 0 });
    }
}
