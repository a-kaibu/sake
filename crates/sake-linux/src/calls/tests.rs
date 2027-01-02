use super::*;

#[test]
fn errors_come_back_as_negative_numbers() {
    // 本物の Linux の番号 (asm-generic/errno-base.h・errno.h)。
    let numbers = [(Errno::NotPermitted, 1), (Errno::NoProcess, 3), (Errno::BadDescriptor, 9), (Errno::NoMemory, 12), (Errno::Access, 13), (Errno::BadAddress, 14), (Errno::Busy, 16), (Errno::Exists, 17), (Errno::NoDevice, 19), (Errno::Invalid, 22), (Errno::NotTerminal, 25), (Errno::NotSeekable, 29), (Errno::NoCall, 38), (Errno::NoEntry, 2), (Errno::Io, 5), (Errno::NothingThere, 6), (Errno::Again, 11), (Errno::NotDirectory, 20), (Errno::IsDirectory, 21), (Errno::TooManyOpen, 24), (Errno::TooLarge, 27), (Errno::NoSpace, 28), (Errno::NoReader, 32), (Errno::Range, 34), (Errno::TooLong, 36), (Errno::IllegalSequence, 84), (Errno::NotEmpty, 39), (Errno::TooManyLinks, 40), (Errno::Overflow, 75)];
    for (error, number) in numbers {
        assert_eq!(answer(Err(error)), 0u64.wrapping_sub(number));
    }
    assert_eq!(answer(Ok(5)), 5);
}

#[test]
fn transfers_are_cut_at_the_limit() {
    assert_eq!([0, 5, 0x7FFF_EFFF, 0x7FFF_F000, 0x1_0000_0001, u64::MAX].map(transfer), [0, 5, 0x7FFF_EFFF, 0x7FFF_F000, 0x7FFF_F000, 0x7FFF_F000]);
}

#[test]
fn wide_identities_overflow_in_the_old_calls() {
    assert_eq!([0, 1000, 0xFFFF, 0x1_0000, u32::MAX].map(narrow), [0, 1000, 0xFFFF, 65534, 65534]);
    assert_eq!([0, 1000, 0xFFFF, 0x1_0000, 0x2_0005, u32::MAX].map(widen), [0, 1000, u32::MAX, 0, 5, u32::MAX]);
}
