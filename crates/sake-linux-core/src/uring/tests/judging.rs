//! 要求の欄の読みと、受け付けるときの判断。

use crate::uring::Closing;
use proptest::prelude::*;

use super::index;
use crate::uring::{Buffer, Completion, Direction, Entry, Offset, Operation, TransferFlags, Verdict, judge, probe, supported};

/// 行える操作。
const HELD: [u8; 34] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 16, 18, 19, 21, 22, 23, 26, 27, 29, 31, 32, 34, 35, 36, 37, 38, 39, 45, 54];

/// 乱数で見つかった入力: 成功の答えを置かない指定の付いた、連ねる繰り返しの accept。6.8 の `io_accept_prep` は断らず、
/// 本物の Linux の答えは場面 `ring_quiet_repeats` で比べる。
#[test]
fn a_quiet_repeating_accept_is_performed() {
    let entry = Entry { opcode: 13, flags: 68, priority: 1, descriptor: -1, offset: 0, address: 0, length: 0, operation_flags: 0, user_data: 5, buffer_index: 0, personality: 0, file_index: 0, address3: 0 };
    let operation = Operation::Accept { descriptor: -1, at: 0, size: 0, flags: 0, repeating: true, into: None };
    assert_eq!(judge(&entry), Verdict::Perform { operation, user_data: 5, quiet: true, fixed: false });
}

proptest! {
    #[test]
    fn entries_are_read_from_their_fields(bytes in proptest::collection::vec(any::<u8>(), 64)) {
        let bytes: [u8; 64] = bytes.try_into().unwrap();
        let entry = Entry::read(&bytes);
        prop_assert_eq!((entry.opcode, entry.flags), (bytes[0], bytes[1]));
        prop_assert_eq!(entry.priority.to_le_bytes(), [bytes[2], bytes[3]]);
        prop_assert_eq!(&entry.descriptor.to_le_bytes(), &bytes[4..8]);
        prop_assert_eq!(&entry.offset.to_le_bytes(), &bytes[8..16]);
        prop_assert_eq!(&entry.address.to_le_bytes(), &bytes[16..24]);
        prop_assert_eq!(&entry.length.to_le_bytes(), &bytes[24..28]);
        prop_assert_eq!(&entry.operation_flags.to_le_bytes(), &bytes[28..32]);
        prop_assert_eq!(&entry.user_data.to_le_bytes(), &bytes[32..40]);
        prop_assert_eq!(&entry.buffer_index.to_le_bytes(), &bytes[40..42]);
        prop_assert_eq!(&entry.personality.to_le_bytes(), &bytes[42..44]);
        prop_assert_eq!(&entry.file_index.to_le_bytes(), &bytes[44..48]);
    }

    #[test]
    fn entries_are_judged_as_linux_does(opcode in prop_oneof![any::<u8>(), Just(0_u8)], flags in any::<u8>(), priority in 0_u16..2, personality in 0_u16..2, user_data in any::<u64>()) {
        let entry = Entry { opcode, flags, priority, descriptor: -1, offset: 0, address: 0, length: 0, operation_flags: 0, user_data, buffer_index: 0, personality, file_index: 0, address3: 0 };
        let refused = |number: i32| Verdict::Refused(Completion { user_data, result: number.wrapping_neg(), flags: 0, chain: None, hidden: false });
        let held = HELD.contains(&opcode);
        let moves = [1, 2, 22, 23].contains(&opcode);
        let fixed = flags & 0x01 != 0;
        let expected = if opcode >= 55 || flags & 0x80 != 0 {
            Some(refused(22))
        } else if !held {
            Some(Verdict::Unheld(opcode))
        } else if flags & 0x20 != 0 && ![1, 10, 22, 27].contains(&opcode) {
            Some(refused(95))
        } else if (!moves && ![9, 10, 13, 26, 27].contains(&opcode) && priority != 0) || personality != 0 {
            Some(refused(22))
        } else if opcode == 0 {
            Some(Verdict::Done { completion: Completion { user_data, result: 0, flags: 0, chain: None, hidden: flags & 0x40 != 0 }, quiet: flags & 0x40 != 0 })
        } else if opcode == 1 && flags & 0x20 != 0 {
            // (組から選ぶ readv の並びは一つ)
            Some(refused(22))
        } else if opcode == 31 {
            // (記述子の欄の数が -1)
            Some(refused(7))
        } else if opcode == 32 || (moves && priority != 0) {
            Some(refused(22))
        } else if opcode == 11 || opcode == 15 || (fixed && opcode == 12) {
            // (長さが 1 でない時間切れと連結の時間切れ、登録した記述子を指す取り消し)
            Some(refused(22))
        } else if [6, 7, 12, 14].contains(&opcode) && !(fixed && opcode == 6) {
            None
        } else if (fixed && [18, 19, 21, 35, 36, 37, 38, 39].contains(&opcode)) || (!fixed && opcode == 54) {
            Some(refused(9))
        } else {
            None
        };
        if let Some(expected) = expected {
            prop_assert_eq!(judge(&entry), expected);
        } else {
            let performed = matches!(judge(&entry), Verdict::Perform { user_data: given, quiet, fixed: marked, .. } if given == user_data && quiet == (flags & 0x40 != 0) && (!marked || fixed));
            prop_assert!(performed);
        }
        prop_assert_eq!(supported(opcode), held);
    }

    #[test]
    fn descriptor_operations_read_their_fields(
        opcode in prop_oneof![Just(1_u8), Just(2), Just(3), Just(19), Just(22), Just(23)],
        offset in prop_oneof![Just(0_u64), Just(u64::MAX), any::<u64>()],
        address in prop_oneof![Just(0_u64), any::<u64>()],
        length in prop_oneof![Just(0_u32), any::<u32>()],
        operation_flags in prop_oneof![Just(0_u32), 0_u32..0x40],
        priority in prop_oneof![Just(0_u16), any::<u16>()],
        buffer_index in prop_oneof![Just(0_u16), any::<u16>()],
        file_index in prop_oneof![Just(0_u32), any::<u32>()],
    ) {
        let entry = Entry { opcode, flags: 0, priority, descriptor: 7, offset, address, length, operation_flags, user_data: 1, buffer_index, personality: 0, file_index, address3: 0 };
        let refused = Verdict::Refused(Completion { user_data: 1, result: -22, flags: 0, chain: None, hidden: false });
        let at = match offset.cast_signed() {
            -1 => Offset::Current,
            at if at >= 0 => Offset::At(at),
            _ => Offset::Negative,
        };
        let perform = |operation| Verdict::Perform { operation, user_data: 1, quiet: false, fixed: false };
        let expected = match opcode {
            3 if priority != 0 || address != 0 || buffer_index != 0 || file_index != 0 || operation_flags > 1 => refused,
            3 => perform(Operation::Sync { descriptor: 7, ranged: offset.cast_signed() >= 0 }),
            19 if priority != 0 || offset != 0 || address != 0 || length != 0 || operation_flags != 0 || buffer_index != 0 || file_index != 0 => refused,
            19 => perform(Operation::Close { target: Closing::Descriptor(7) }),
            _ if priority != 0 && priority < 0x2000 => refused,
            _ if priority != 0 || (operation_flags != 0 && operation_flags < 0x20) => Verdict::Unheld(opcode),
            _ => perform(Operation::Transfer {
                direction: if opcode == 1 || opcode == 22 { Direction::Read } else { Direction::Write },
                descriptor: 7,
                offset: at,
                buffer: if opcode < 3 { Buffer::Vector { address, count: length } } else { Buffer::One { address, length } },
                flags: if operation_flags == 0 { TransferFlags::None } else { TransferFlags::Unknown },
            }),
        };
        prop_assert_eq!(judge(&entry), expected);
    }

    #[test]
    fn the_probe_lists_what_can_be_done(wanted in 0_u32..300) {
        let bytes = probe(wanted);
        let listed = index(wanted.min(55));
        prop_assert_eq!(bytes.len(), listed.saturating_mul(8).saturating_add(16));
        prop_assert_eq!((bytes[0], usize::from(bytes[1])), (54, listed));
        for (opcode, entry) in bytes[16..].chunks(8).enumerate() {
            prop_assert_eq!(usize::from(entry[0]), opcode);
            prop_assert_eq!(entry[2], u8::from(HELD.iter().any(|&held| usize::from(held) == opcode)));
        }
    }
}
