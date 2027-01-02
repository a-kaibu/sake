//! ファイルを開く要求と状態を読む要求の欄の性質。

use proptest::prelude::*;

use crate::uring::{Completion, Entry, Operation, Verdict, judge};

proptest! {
    #[test]
    fn opening_requests_are_checked_as_linux_does(opens in any::<bool>(), fixed in any::<bool>(), buffer_index in 0_u16..2, file_index in 0_u32..2, address in any::<u64>(), offset in any::<u64>(), length in any::<u32>(), operation_flags in any::<u32>(), descriptor in any::<i32>()) {
        let opcode = if opens { 18 } else { 21 };
        let entry = Entry { opcode, flags: u8::from(fixed), priority: 0, descriptor, offset, address, length, operation_flags, user_data: 3, buffer_index, personality: 0, file_index };
        let refused = |result| Verdict::Refused(Completion { user_data: 3, result, flags: 0, chain: None, hidden: false });
        let perform = |operation| Verdict::Perform { operation, user_data: 3, quiet: false, fixed: false };
        // 手本: 6.8 の `__io_openat_prep` と `io_statx_prep`。
        let expected = if opens {
            if buffer_index != 0 { refused(-22) } else if fixed { refused(-9) } else if file_index != 0 { Verdict::Unheld(18) } else { perform(Operation::Open { directory: descriptor, address, flags: operation_flags, mode: length }) }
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
