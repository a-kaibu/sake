use super::*;

proptest! {
    #[test]
    fn the_table_keeps_what_it_is_given(
        count in prop_oneof![Just(0_u32), 1_u32..8, any::<u32>()],
        limit in 0_u32..16,
        size in 1_usize..8,
        changes in proptest::collection::vec((0_u32..10, proptest::option::of(any::<u64>())), 0..16),
        offset in prop_oneof![0_u32..10, any::<u32>()],
        index in -2_i32..10,
    ) {
        let admitted = admits(Asking { count, limit });
        let expected = if count == 0 {
            Err(Errno::Invalid)
        } else if count > limit || count > 1 << 20 {
            Err(Errno::TooManyOpen)
        } else {
            Ok(())
        };
        prop_assert_eq!(admitted, expected);
        let mut model = vec![None; size];
        let mut table = Registered::new(model.clone());
        for (slot, value) in changes {
            let previous = table.replace(slot, value);
            if let Some(held) = model.get_mut(usize::try_from(slot).unwrap()) {
                prop_assert_eq!(std::mem::replace(held, value), previous);
            } else {
                prop_assert_eq!(previous, value);
            }
        }
        prop_assert_eq!(table.held(), model.iter().flatten().copied().collect::<Vec<u64>>());
        prop_assert_eq!(table.get(index), usize::try_from(index).ok().and_then(|at| model.get(at).copied().flatten()));
        let inside = offset.checked_add(count).map(|end| usize::try_from(end).unwrap() <= size);
        prop_assert_eq!(table.check(Span { offset, count }), match inside {
            None => Err(Errno::Overflow),
            Some(true) => Ok(()),
            Some(false) => Err(Errno::Invalid),
        });
    }

    #[test]
    fn an_operation_can_be_pointed_elsewhere(fd in any::<i32>(), to in any::<i32>()) {
        let sync = Operation::Sync { descriptor: fd, ranged: true };
        prop_assert_eq!(sync.descriptor(), Some(fd));
        prop_assert_eq!(sync.redirected(to).descriptor(), Some(to));
        let remove = Operation::PollRemove { target: 0, update: None };
        prop_assert_eq!(remove.redirected(to), remove);
        prop_assert_eq!(remove.descriptor(), None);
    }
}
