//! 名前を変える要求の欄の性質。

use proptest::prelude::*;

use crate::uring::{Completion, Entry, NameChange, Named, Operation, Verdict, judge};

/// 手本: 6.8 の `fs.c` の各 `prep`。断る誤り、または行う操作。
fn expected(entry: &Entry) -> Result<NameChange, i32> {
    let unused = match entry.opcode {
        36 => [entry.offset, u64::from(entry.length)],
        37 => [entry.offset, u64::from(entry.operation_flags)],
        38 => [u64::from(entry.length), u64::from(entry.operation_flags)],
        _ => [0, 0],
    };
    if unused != [0, 0] || entry.buffer_index != 0 || entry.file_index != 0 {
        return Err(-22);
    }
    if entry.flags & 1 != 0 {
        return Err(-9);
    }
    let first = Named { directory: entry.descriptor, address: entry.address };
    let second = Named { directory: i32::from_ne_bytes(entry.length.to_ne_bytes()), address: entry.offset };
    match entry.opcode {
        35 => Ok(NameChange::Rename { from: first, to: second, flags: entry.operation_flags }),
        36 if entry.operation_flags == 0 || entry.operation_flags == 0x200 => Ok(NameChange::Remove { at: first, flags: entry.operation_flags }),
        36 => Err(-22),
        37 => Ok(NameChange::MakeDirectory { at: first, mode: entry.length }),
        38 => Ok(NameChange::Symlink { target: entry.address, link: Named { directory: entry.descriptor, address: entry.offset } }),
        _ => Ok(NameChange::Link { from: first, to: second, flags: entry.operation_flags }),
    }
}

proptest! {
    #[test]
    fn name_changes_are_checked_as_linux_does(
        (opcode, fixed, buffer_index, file_index) in (35_u8..40, any::<bool>(), 0_u16..2, 0_u32..2),
        (address, offset, length, operation_flags, descriptor) in (any::<u64>(), prop_oneof![Just(0_u64), any::<u64>()], prop_oneof![Just(0_u32), any::<u32>()], prop_oneof![Just(0_u32), Just(0x200_u32), any::<u32>()], any::<i32>()),
    ) {
        let entry = Entry { opcode, flags: u8::from(fixed), priority: 0, descriptor, offset, address, length, operation_flags, user_data: 3, buffer_index, personality: 0, file_index, address3: 0 };
        let answer = match expected(&entry) {
            Ok(change) => Verdict::Perform { operation: Operation::Names(change), user_data: 3, quiet: false, fixed: false },
            Err(result) => Verdict::Refused(Completion { user_data: 3, result, flags: 0, chain: None, hidden: false }),
        };
        prop_assert_eq!(judge(&entry), answer);
    }
}
