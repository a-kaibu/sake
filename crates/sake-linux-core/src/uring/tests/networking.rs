use proptest::prelude::*;

use crate::uring::Destination;
use crate::uring::{Choice, Completion, Entry, Manner, Operation, Poll, Polls, Sending, Then, Verdict, Woke, judge};

fn entry(opcode: u8, priority: u16, [offset, file_index]: [u32; 2], operation_flags: u32) -> Entry {
    Entry { opcode, flags: 0, priority, descriptor: 5, offset: offset.into(), address: 0x1000, length: 0, operation_flags, user_data: 9, buffer_index: 0, personality: 0, file_index, address3: 0 }
}

fn perform(operation: Operation) -> Verdict {
    Verdict::Perform { operation, user_data: 9, quiet: false, fixed: false }
}

fn refused() -> Verdict {
    Verdict::Refused(Completion { user_data: 9, result: -22, flags: 0, chain: None, hidden: false })
}

proptest! {
    #[test]
    fn sends_and_receives_read_their_fields(receives in any::<bool>(), priority in 0_u16..16, offset in 0_u32..2, file_index in prop_oneof![Just(0_u32), Just(16), Just(1 << 16)], flags in prop_oneof![Just(0_u32), Just(0x40), Just(0x100)]) {
        let opcode = if receives { 27 } else { 26 };
        let known = if receives { priority & !7 == 0 } else { priority & !1 == 0 };
        let fields = if receives { offset == 0 && file_index == 0 } else { file_index >> 16 == 0 };
        let expected = if !fields || !known || priority & 2 != 0 {
            refused()
        } else if priority & 4 != 0 {
            Verdict::Unheld(opcode)
        } else {
            let flags = if receives { flags } else { flags | 0x4000 };
            let sending = if receives { Sending::Receive } else { Sending::Send { to: offset.into(), to_length: u16::try_from(file_index).unwrap() } };
            let manner = Manner { poll_first: priority & 1 != 0, dont_wait: flags & 0x40 != 0, wait_all: flags & 0x100 != 0, repeating: false };
            perform(Operation::Message { sending, descriptor: 5, address: 0x1000, length: 0, flags, manner, choice: Choice::Address })
        };
        prop_assert_eq!(judge(&entry(opcode, priority, [offset, file_index], flags)), expected);
    }

    #[test]
    fn repeating_message_receives_need_a_group(select in any::<bool>(), flags in prop_oneof![Just(0_u32), Just(0x40), Just(0x100), Just(0x140)], length in 0_u32..3) {
        let mut asked = entry(10, 2, [0, 0], flags);
        (asked.flags, asked.length) = (if select { 0x20 } else { 0 }, length);
        let expected = if !select || flags & 0x100 != 0 {
            refused()
        } else {
            let manner = Manner { poll_first: false, dont_wait: flags & 0x40 != 0, wait_all: false, repeating: true };
            perform(Operation::Message { sending: Sending::ReceiveMessage, descriptor: 5, address: 0x1000, length, flags, manner, choice: Choice::Group(0) })
        };
        prop_assert_eq!(judge(&asked), expected);
    }

    #[test]
    fn accepts_connects_and_shutdowns_read_their_fields(priority in 0_u16..3, offset in 0_u32..40, flags in prop_oneof![Just(0_u32), Just(1), Just(0o4000), Just(0o2_000_000)]) {
        let accepted = if priority > 1 || flags == 1 {
            refused()
        } else {
            perform(Operation::Accept { descriptor: 5, at: 0x1000, size: offset.into(), flags, repeating: priority == 1, into: None })
        };
        prop_assert_eq!(judge(&entry(13, priority, [offset, 0], flags)), accepted);
        let connected = if priority != 0 || flags != 0 { refused() } else { perform(Operation::Connect { descriptor: 5, at: 0x1000, length: offset }) };
        prop_assert_eq!(judge(&entry(16, priority, [offset, 0], flags)), connected);
        // (shutdown は番地を使わない)
        let shut = Entry { address: 0, ..entry(34, priority, [offset, 0], flags) };
        let expected = if priority != 0 || offset != 0 || flags != 0 { refused() } else { perform(Operation::Shutdown { descriptor: 5, how: 0 }) };
        prop_assert_eq!(judge(&shut), expected);
    }

    #[test]
    fn requests_of_ended_threads_are_canceled_when_woken(threads in proptest::collection::vec(1_u32..4, 0..8), gone in 1_u32..4, done in 0_u32..3) {
        let operation = Operation::Shutdown { descriptor: 5, how: 0 };
        let mut polls = Polls::default();
        for (at, &thread) in threads.iter().enumerate() {
            polls.arm(Poll { user_data: u64::try_from(at).unwrap(), events: 1, description: 1, held: true, quiet: false, chain: None, thread, orphaned: false, then: Some(Then { operation, done: 0 }), repeating: None });
        }
        let first = polls.newest_first().next().copied();
        if let Some(first) = first {
            polls.advance(&first, Then { done, ..first.then.unwrap() });
            let advanced = polls.newest_first().next().copied().unwrap();
            prop_assert_eq!(advanced.then, Some(Then { operation, done }));
            prop_assert_eq!(advanced.opcode(), 34);
            prop_assert_eq!(advanced.canceled().result, if done == 0 { -125 } else { i32::try_from(done).unwrap() });
        }
        polls.orphan(|thread| thread != gone);
        prop_assert!(polls.newest_first().all(|poll| poll.orphaned == (poll.thread == gone)));
        let quiet = polls.fire(u32::MAX, |_| Ok::<Option<Woke>, std::convert::Infallible>(Some(Woke { events: 0, stirred: true }))).unwrap();
        prop_assert!(quiet.is_empty());
        let fired = polls.fire(u32::MAX, |_| Ok::<Option<Woke>, std::convert::Infallible>(Some(Woke { events: 1, stirred: true }))).unwrap();
        // (起こされた順は古い順。操作を残した要求も取り消す)
        prop_assert!(fired.windows(2).all(|pair| pair[0].poll.user_data < pair[1].poll.user_data));
        prop_assert_eq!(fired.len(), threads.iter().filter(|&&thread| thread == gone).count());
        prop_assert!(fired.iter().all(|fired| fired.poll.thread == gone && fired.answer == Some(fired.poll.canceled())));
        prop_assert!(polls.newest_first().all(|poll| poll.thread != gone));
    }
}

proptest! {
    #[test]
    fn sockets_read_their_fields(
        descriptor in any::<i32>(),
        offset in prop_oneof![0_u64..0x20, Just(0x80_000_u64), Just(0x800_u64), Just(0x1_0000_0001_u64), any::<u64>()],
        length in any::<u32>(),
        address in prop_oneof![Just(0_u64), any::<u64>()],
        priority in prop_oneof![Just(0_u16), 0_u16..2],
        file_index in prop_oneof![Just(0_u32), Just(u32::MAX), 1_u32..4],
    ) {
        let entry = Entry { opcode: 45, flags: 0, priority, descriptor, offset, address, length, operation_flags: 0, user_data: 1, buffer_index: 0, personality: 0, file_index, address3: 0 };
        let kind = u32::try_from(offset % 0x1_0000_0000).unwrap();
        let unknown = kind & !(0xf | 0x8_0000 | 0x800) != 0;
        let refused = priority != 0 || address != 0 || unknown || (file_index != 0 && kind & 0x8_0000 != 0);
        let into = (file_index != 0).then(|| if file_index == u32::MAX { Destination::Free } else { Destination::Slot(file_index.wrapping_sub(1)) });
        let expected = if refused {
            Verdict::Refused(Completion { user_data: 1, result: -22, flags: 0, chain: None, hidden: false })
        } else {
            Verdict::Perform { operation: Operation::Socket { domain: descriptor.cast_unsigned(), kind, protocol: length, into }, user_data: 1, quiet: false, fixed: false }
        };
        prop_assert_eq!(judge(&entry), expected);
    }
}
