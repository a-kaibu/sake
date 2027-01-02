//! ファイルを開く要求と状態を読む要求の欄の性質。

use crate::uring::{Destination, admits_destination};
use proptest::prelude::*;

use crate::uring::{Completion, Entry, Operation, Verdict, judge};

proptest! {
    #[test]
    fn epoll_requests_are_checked_as_linux_does(fixed in any::<bool>(), buffer_index in 0_u16..2, file_index in 0_u32..2, address in any::<u64>(), offset in any::<u64>(), length in any::<u32>(), descriptor in any::<i32>()) {
        let entry = Entry { opcode: 29, flags: u8::from(fixed), priority: 0, descriptor, offset, address, length, operation_flags: 0, user_data: 3, buffer_index, personality: 0, file_index, address3: 0 };
        // 手本: 6.8 の `io_epoll_ctl_prep`。記述子の欄は下の 32 ビット。
        let watched = i32::from_ne_bytes(u32::try_from(offset & 0xFFFF_FFFF).unwrap().to_ne_bytes());
        let expected = if buffer_index != 0 || file_index != 0 {
            Verdict::Refused(Completion { user_data: 3, result: -22, flags: 0, chain: None, hidden: false })
        } else {
            Verdict::Perform { operation: Operation::EpollControl { epoll: descriptor, operation: length, descriptor: watched, address }, user_data: 3, quiet: false, fixed: false }
        };
        prop_assert_eq!(judge(&entry), expected);
    }

    #[test]
    fn opening_requests_are_checked_as_linux_does(opens in any::<bool>(), fixed in any::<bool>(), buffer_index in 0_u16..2, file_index in 0_u32..2, address in any::<u64>(), offset in any::<u64>(), length in any::<u32>(), operation_flags in any::<u32>(), descriptor in any::<i32>()) {
        let opcode = if opens { 18 } else { 21 };
        let entry = Entry { opcode, flags: u8::from(fixed), priority: 0, descriptor, offset, address, length, operation_flags, user_data: 3, buffer_index, personality: 0, file_index, address3: 0 };
        let refused = |result| Verdict::Refused(Completion { user_data: 3, result, flags: 0, chain: None, hidden: false });
        let perform = |operation| Verdict::Perform { operation, user_data: 3, quiet: false, fixed: false };
        // 手本: 6.8 の `__io_openat_prep` と `io_statx_prep`。
        let expected = if opens {
            if buffer_index != 0 { refused(-22) } else if fixed { refused(-9) } else { perform(Operation::Open { directory: descriptor, address, flags: operation_flags, mode: length, into: slot_named(file_index) }) }
        } else if buffer_index != 0 || file_index != 0 {
            refused(-22)
        } else if fixed {
            refused(-9)
        } else {
            perform(Operation::Stat { directory: descriptor, address, flags: operation_flags, mask: length, answer: offset })
        };
        prop_assert_eq!(judge(&entry), expected);
    }
}

/// `file_index` の指す枠。
fn slot_named(file_index: u32) -> Option<Destination> {
    (file_index != 0).then(|| if file_index == u32::MAX { Destination::Free } else { Destination::Slot(file_index.wrapping_sub(1)) })
}

proptest! {
    #[test]
    fn slots_refuse_close_on_exec(file_index in prop_oneof![Just(0_u32), any::<u32>()], flags in any::<u32>()) {
        let answer = admits_destination(slot_named(file_index), flags);
        prop_assert_eq!(answer.is_err(), file_index != 0 && flags & 0x8_0000 != 0);
    }
}
