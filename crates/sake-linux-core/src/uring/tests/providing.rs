use std::collections::VecDeque;

use proptest::prelude::*;

use crate::errno::Errno;
use crate::uring::{BufferLength, Buffer, Change, Choice, Completion, Entry, Fate, Groups, Offered, Operation, Provision, Use, Verdict, buffer_flags, fate, judge};

/// 組の手本。
type Model = sake_ordered::BTreeMap<u16, VecDeque<Offered>>;

/// `IOSQE_BUFFER_SELECT` の要求。
fn selecting(opcode: u8, operation_flags: u32, length: u32, group: u16) -> Option<Operation> {
    let entry = Entry { opcode, flags: 0x20, priority: 0, descriptor: 4, offset: 0, address: 0, length, operation_flags, user_data: 1, buffer_index: group, personality: 0, file_index: 0 };
    match judge(&entry) {
        Verdict::Perform { operation, .. } => Some(operation),
        Verdict::Done { .. } | Verdict::Refused(_) | Verdict::Unheld(_) => None,
    }
}

proptest! {
    #[test]
    fn groups_are_used_in_the_order_given(
        steps in proptest::collection::vec((0_u8..4, 0_u16..3, 0_u32..5, 0_u32..40, any::<u16>()), 0..24),
    ) {
        let (mut groups, mut model) = (Groups::default(), Model::new());
        for (step, group, count, length, first) in steps {
            match step {
                0 => {
                    groups.provide(Provision { group, address: 0x1000, length, count, first });
                    let buffers = model.entry(group).or_default();
                    for at in 0..count {
                        let address = 0x1000_u64.wrapping_add(u64::from(at.wrapping_mul(length)));
                        buffers.push_back(Offered { address, length, id: first.wrapping_add(u16::try_from(at).unwrap()) });
                    }
                }
                1 => {
                    let wanted = usize::try_from(count).unwrap();
                    let expected = match model.get_mut(&group) {
                        Some(buffers) => {
                            let removed = wanted.min(buffers.len());
                            buffers.drain(..removed);
                            Ok(removed)
                        }
                        None => Err(Errno::NoEntry),
                    };
                    prop_assert_eq!(groups.remove(group, wanted), expected);
                }
                _ => {
                    let taken = groups.take(group);
                    prop_assert_eq!(taken, model.get_mut(&group).and_then(VecDeque::pop_front));
                    let Some(buffer) = taken else { continue };
                    let fitted = buffer.fitted(count);
                    prop_assert!(fitted <= buffer.length && (count == 0 || fitted <= count));
                    prop_assert_eq!(buffer.flags(), buffer_flags(buffer.id));
                    prop_assert_eq!((buffer.flags() & 0xFFFF, buffer.flags() >> 16), (1, u32::from(buffer.id)));
                    if step == 3 {
                        groups.put_back(group, buffer);
                        model.entry(group).or_default().push_front(buffer);
                    }
                }
            }
        }
    }

    #[test]
    fn a_buffer_is_used_only_when_linux_uses_it(result in prop_oneof![Just(-11_i32), Just(0), any::<i32>()], done in 0_u32..3, dont_wait in any::<bool>()) {
        prop_assert_eq!(fate(Use::Read, Ok(result)), Fate::Used);
        let received = fate(Use::Receive { dont_wait }, Ok(result));
        let used = result > 0 || (dont_wait && result == -11);
        prop_assert_eq!(received, if used { Fate::Used } else { Fate::Returned });
        let blocked = if done == 0 { Fate::Returned } else { Fate::Kept };
        prop_assert_eq!((fate(Use::Read, Err(done)), fate(Use::Receive { dont_wait }, Err(done))), (blocked, blocked));
    }

    #[test]
    fn selecting_requests_take_the_chosen_buffer(
        receives in any::<bool>(),
        dont_wait in any::<bool>(),
        length in 0_u32..40,
        size in 0_u32..40,
        next in 0_u32..40,
        group in any::<u16>(),
        id in any::<u16>(),
    ) {
        let (opcode, operation_flags) = if receives { (27, if dont_wait { 0x40 } else { 0 }) } else { (22, 0) };
        let operation = selecting(opcode, operation_flags, length, group).unwrap();
        let chosen = operation.selecting().unwrap();
        let used = if receives { Use::Receive { dont_wait } } else { Use::Read };
        prop_assert_eq!((chosen.group, chosen.wanted, chosen.used), (group, length, used));
        prop_assert_eq!(operation.held_flags(), 0);
        let buffer = Offered { address: 0x2000, length: size, id };
        let concrete = operation.with_buffer(buffer);
        prop_assert_eq!(concrete.selecting(), None);
        prop_assert_eq!(concrete.with_buffer(buffer), concrete);
        let held = match concrete {
            Operation::Message { address, length: taken, choice, .. } => {
                prop_assert_eq!((address, taken, choice), (0x2000, buffer.fitted(length), Choice::Held { group, id }));
                buffer_flags(id)
            }
            Operation::Transfer { buffer: taken, .. } => {
                prop_assert_eq!(taken, Buffer::One { address: 0x2000, length: buffer.fitted(length) });
                0
            }
            other @ (Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. }) => return Err(TestCaseError::fail(format!("選んだ要求の形: {other:?}"))),
        };
        prop_assert_eq!(concrete.held_flags(), held);
        let narrowed = operation.narrowed(BufferLength(next)).selecting().unwrap();
        prop_assert_eq!((narrowed.group, narrowed.wanted), (group, next));
    }

    #[test]
    fn repeating_requests_go_on_while_they_move(multishot in any::<bool>(), selects in any::<bool>(), wait_all in any::<bool>(), length in 0_u32..2, result in -2_i32..3) {
        let entry = Entry { opcode: 27, flags: if selects { 0x20 } else { 0 }, priority: if multishot { 2 } else { 0 }, descriptor: 4, offset: 0, address: 0, length, operation_flags: if wait_all { 0x100 } else { 0 }, user_data: 1, buffer_index: 5, personality: 0, file_index: 0 };
        let valid = !multishot || (selects && !wait_all && length == 0);
        match judge(&entry) {
            Verdict::Perform { operation, .. } => {
                prop_assert!(valid);
                prop_assert_eq!(operation.repeating(), multishot);
                prop_assert_eq!(operation.goes_on(result), multishot && result > 0);
            }
            verdict @ (Verdict::Done { .. } | Verdict::Refused(_) | Verdict::Unheld(_)) => {
                let refused = Verdict::Refused(Completion { user_data: 1, result: -22, flags: 0, chain: None, hidden: false });
                prop_assert_eq!((valid, verdict), (false, refused));
            }
        }
    }

    #[test]
    fn buffer_changes_are_checked_as_linux_does(
        removes in any::<bool>(),
        count in prop_oneof![Just(0_i32), Just(-1), Just(65536), Just(65537), 1_i32..4],
        address in prop_oneof![Just(0x1000_u64), Just(u64::MAX), Just(1 << 63)],
        length in prop_oneof![Just(0_u32), Just(16)],
        offset in prop_oneof![Just(0_u64), Just(65535), Just(65536)],
        flags in 0_u32..2,
    ) {
        let opcode = if removes { 32 } else { 31 };
        let (address, length, offset) = if removes && flags == 0 && offset == 0 && length == 0 { (0, 0, 0) } else { (address, length, offset) };
        let entry = Entry { opcode, flags: 0, priority: 0, descriptor: count, offset, address, length, operation_flags: flags, user_data: 1, buffer_index: 5, personality: 0, file_index: 0 };
        let refused = |result: i32| Verdict::Refused(Completion { user_data: 1, result, flags: 0, chain: None, hidden: false });
        let perform = |change| Verdict::Perform { operation: Operation::Buffers(change), user_data: 1, quiet: false, fixed: false };
        let known = u32::try_from(count).ok().filter(|count| (1..=65536).contains(count));
        let end = u64::from(length).checked_mul(count.unsigned_abs().into()).and_then(|size| address.checked_add(size));
        let expected = if removes {
            match known {
                Some(count) if flags == 0 && address == 0 && length == 0 && offset == 0 => perform(Change::Remove { group: 5, count }),
                Some(_) | None => refused(-22),
            }
        } else if flags != 0 {
            refused(-22)
        } else {
            match (known, end) {
                (None, _) => refused(-7),
                (Some(_), None) => refused(-75),
                (Some(_), Some(end)) if end > 1 << 63 => refused(-14),
                (Some(count), Some(_)) => match u16::try_from(offset) {
                    Err(_) => refused(-7),
                    Ok(first) if u32::from(first).saturating_add(count) > 65536 => refused(-22),
                    Ok(first) => perform(Change::Provide(Provision { group: 5, address, length, count, first })),
                },
            }
        };
        prop_assert_eq!(judge(&entry), expected);
    }
}
