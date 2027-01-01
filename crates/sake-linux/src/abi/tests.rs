use super::*;
use proptest::prelude::*;

#[test]
fn ranges_past_the_end_are_out_of_reach() {
    let end = Abi::Arm64.task_end();
    let reached = [(0, 0), (end, 0), (end - 1, 1), (end - 1, 2), (end + 1, 0), (1 << 56, 1), (u64::MAX, 1), (0, u64::MAX)].map(|(at, len)| Abi::Arm64.reaches(at, len));
    assert_eq!(reached, [true, true, true, false, false, false, false, false]);
    assert!(Abi::I386.reaches(u64::from(u32::MAX), u64::from(u32::MAX)));
}

#[test]
fn open_flags_change_places() {
    // (Arm64 の fcntl.h の O_DIRECTORY・O_NOFOLLOW・O_DIRECT・O_LARGEFILE と、i386 のもの)
    let pairs = [(0o40_000, 0o200_000), (0o100_000, 0o400_000), (0o200_000, 0o40_000), (0o400_000, 0o100_000), (0o2_003_777, 0o2_003_777)];
    for (own, common) in pairs {
        assert_eq!((Abi::Arm64.open_flags(own), Abi::Arm64.open_flags(common), Abi::I386.open_flags(own)), (common, own, own));
    }
}

#[test]
fn positions_are_read_at_the_width_of_the_process() {
    let (low, high) = (0xFFFF_FFFE, 1);
    assert_eq!([Abi::I386, Abi::Arm64].map(|abi| (abi.signed(low), abi.position([low, high]))), [(-2, 0x1_FFFF_FFFE), (0xFFFF_FFFE, 0xFFFF_FFFE)]);
    assert_eq!((Abi::Arm64.signed(u64::MAX), Abi::Arm64.position([u64::MAX, 0])), (-1, -1));
}

#[test]
fn words_read_back() {
    let words = [1, 0x1_0000_0002, u64::MAX];
    assert_eq!(Abi::Arm64.decode(&Abi::Arm64.encode(&words)), words);
    assert_eq!(Abi::I386.decode(&Abi::I386.encode(&words)), [1, 2, u64::from(u32::MAX)]);
    assert_eq!([Abi::I386, Abi::Arm64].map(|abi| (abi.word(), abi.encode(&words).len())), [(4, 12), (8, 24)]);
    assert_eq!(Abi::Arm64.decode(&[1; 15]).len(), 1);
}

#[test]
fn x86_64_keeps_the_addresses_and_flags_as_given() {
    let end = Abi::X64.task_end();
    assert_eq!([(end - 1, 1), (end - 1, 2), (1 << 56, 1), (0, u64::MAX)].map(|(at, len)| Abi::X64.reaches(at, len)), [true, false, false, false]);
    let flags = 0o1_747_777;
    assert_eq!((Abi::X64.open_flags(flags), Abi::X64.untagged(u64::MAX)), (flags, u64::MAX));
    assert_eq!((Abi::X64.word(), Abi::X64.signed(u64::MAX), Abi::X64.longest(Abi::X64.lowest())), (8, -1, end));
}

proptest! {
    #[test]
    fn only_arm64_places_kernel_pages(abi in prop::sample::select(vec![Abi::I386, Abi::X64, Abi::Arm64])) {
        let pages = abi.kernel_pages();
        prop_assert_eq!(pages.is_some(), abi == Abi::Arm64);
        if let Some(pages) = pages {
            prop_assert_eq!((pages.data, pages.code), (0x4000, 0x2000));
            // (`mov x8, #139` と `svc #0`)
            let words: Vec<u32> = pages.entry.chunks(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
            prop_assert_eq!(words, vec![0xD280_1168, 0xD400_0001]);
        }
    }
}
