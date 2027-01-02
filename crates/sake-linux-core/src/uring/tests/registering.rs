use sake_ordered::BTreeSet;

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

proptest! {
    #[test]
    fn free_slots_are_chosen_from_the_hint(size in 1_u32..8, range in (0_u32..8, 0_u32..8), steps in proptest::collection::vec((0_u8..4, 0_u32..10), 0..40)) {
        let mut table = Registered::new((0..size).map(|_| None).collect());
        // (小さなモデル: 埋まった枠の集まりと、探し始める枠と、範囲)
        let (mut full, mut hint, mut start, mut end) = (BTreeSet::new(), 0, 0, size);
        for (kind, slot) in steps {
            match kind {
                0 => {
                    let search = |from: u32, to: u32, full: &BTreeSet<u32>| (from..to.min(size)).find(|at| !full.contains(at));
                    let mut wanted = search(hint, end, &full);
                    if wanted.is_none() && hint != start {
                        wanted = search(start, hint, &full);
                        hint = start;
                    }
                    let got = table.install(Destination::Free, 7);
                    prop_assert_eq!(got.map(|installed| installed.answer), wanted.ok_or(Errno::TooManyInSystem));
                    if let Some(at) = wanted {
                        full.insert(at);
                        hint = at.wrapping_add(1);
                    }
                }
                1 => {
                    let got = table.install(Destination::Slot(slot), 7);
                    prop_assert_eq!(got.is_ok(), slot < size);
                    if slot < size {
                        full.insert(slot);
                        hint = slot.wrapping_add(1);
                    }
                }
                2 => {
                    let wanted = if slot >= size { Err(Errno::Invalid) } else if full.remove(&slot) { Ok(7) } else { Err(Errno::BadDescriptor) };
                    if wanted.is_ok() {
                        hint = slot;
                    }
                    prop_assert_eq!(table.remove(slot), wanted);
                }
                _ => {
                    let (offset, count) = range;
                    let fits = offset.wrapping_add(count) <= size;
                    prop_assert_eq!(table.restrict(Span { offset, count }).is_ok(), fits);
                    if fits {
                        (hint, start, end) = (offset, offset, offset.wrapping_add(count));
                    }
                }
            }
        }
    }
}

proptest! {
    #[test]
    fn a_ring_without_a_table_refuses_every_slot(file_index in prop_oneof![Just(0_u32), Just(u32::MAX), any::<u32>()]) {
        let opening = Operation::Open { directory: 0, address: 0, flags: 0, mode: 0, into: Destination::named(file_index) };
        let refused = opening.destination().map(Destination::without_table);
        let wanted = match file_index {
            0 => None,
            u32::MAX => Some(Errno::TooManyInSystem),
            _ => Some(Errno::NothingThere),
        };
        prop_assert_eq!(refused, wanted);
    }
}

proptest! {
    #[test]
    fn an_install_request_needs_a_slot_and_known_flags(
        fixed in any::<bool>(),
        operation_flags in prop_oneof![0_u32..3, any::<u32>()],
        address3 in prop_oneof![Just(0_u64), any::<u64>()],
        file_index in prop_oneof![Just(0_u32), 1_u32..3],
    ) {
        let entry = Entry { opcode: 54, flags: u8::from(fixed), priority: 0, descriptor: 3, offset: 0, address: 0, length: 0, operation_flags, user_data: 1, buffer_index: 0, personality: 0, file_index, address3 };
        let refused = |result| Verdict::Refused(Completion { user_data: 1, result, flags: 0, chain: None, hidden: false });
        let expected = if address3 != 0 || file_index != 0 {
            refused(-22)
        } else if !fixed {
            refused(-9)
        } else if operation_flags > 1 {
            refused(-22)
        } else {
            let on_exec = if operation_flags == 0 { OnExec::Close } else { OnExec::Keep };
            Verdict::Perform { operation: Operation::Install { descriptor: 3, on_exec }, user_data: 1, quiet: false, fixed: true }
        };
        prop_assert_eq!(judge(&entry), expected);
    }
}
